/** Connections to AI services. The core keeps them with the settings; keys go in and never come out again. */
import { create } from "zustand";
import { Refused, request } from "../core/client";
import { attempt } from "../core/notice";
import { takePreferences } from "../core/preferences";
import type { Checked } from "../generated/Checked";
import type { Kept } from "../generated/Kept";
import type { Service } from "../generated/Service";
import type { Settings } from "../generated/Settings";
import type { Tried } from "../generated/Tried";
import type { Way } from "../generated/Way";
import { said } from "../i18n";

export type Profile = Extract<Way, { by: "open_ai" }>["profile"];

interface Access {
  /** The connection whose details are open. */
  open: string | null;
  /** What the last look at a connection found. */
  checked: Record<string, Checked>;
  /** Connections that are being looked at. */
  busy: Record<string, boolean>;
  tried: Record<string, Tried>;
  /** Why the last change was refused, by connection. */
  trouble: Record<string, string>;
}

export const useAccess = create<Access>(() => ({ open: null, checked: {}, busy: {}, tried: {}, trouble: {} }));

const without = <T>(all: Record<string, T>, id: string): Record<string, T> =>
  Object.fromEntries(Object.entries(all).filter(([key]) => key !== id));

/** Shows the reason beside the connection, where the person is looking. */
async function change<T>(id: string, work: Promise<T>): Promise<T | null> {
  try {
    const result = await work;
    useAccess.setState(s => ({ trouble: without(s.trouble, id) }));
    return result;
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    const text = said(error.text);
    useAccess.setState(s => ({ trouble: { ...s.trouble, [id]: text } }));
    return null;
  }
}

/** Looks whether a connection works. Nothing of a project is sent. */
export async function check(id: string): Promise<void> {
  useAccess.setState(s => ({ busy: { ...s.busy, [id]: true } }));
  const checked = await change(id, request<Checked>("ai.check", { service: id }));
  useAccess.setState(s => ({
    busy: without(s.busy, id),
    checked: checked ? { ...s.checked, [id]: checked } : without(s.checked, id),
  }));
}

export function toggle(id: string): void {
  const open = useAccess.getState().open === id ? null : id;
  useAccess.setState({ open });
  if (open && !useAccess.getState().checked[id]) void check(id);
}

export async function tryModel(id: string, model: string): Promise<void> {
  useAccess.setState(s => ({ busy: { ...s.busy, [id]: true }, tried: without(s.tried, id) }));
  const tried = await change(id, request<Tried>("ai.try", { service: id, model }));
  useAccess.setState(s => ({ busy: without(s.busy, id), tried: tried ? { ...s.tried, [id]: tried } : s.tried }));
  takePreferences(await request<Settings>("settings.get"));
}

/** Keeps a connection as it is now. A new way to reach it has to be looked at again. */
export async function keep(id: string, before: Service, after: Service): Promise<void> {
  const kept = await change(id, request<Kept>("ai.service.set", { id, service: after }));
  if (!kept) return;
  takePreferences(kept.settings);
  useAccess.setState(s => ({ tried: without(s.tried, id) }));
  if (JSON.stringify(before.way) !== JSON.stringify(after.way)) await check(id);
}

export async function add(service: Omit<Service, "key_for">): Promise<void> {
  const kept = await attempt(request<Kept>("ai.service.set", { service }));
  if (!kept) return;
  takePreferences(kept.settings);
  toggle(kept.id);
}

export async function remove(id: string): Promise<void> {
  const settings = await change(id, request<Settings>("ai.service.remove", { service: id }));
  if (!settings) return;
  takePreferences(settings);
  useAccess.setState(s => ({ open: null, checked: without(s.checked, id), tried: without(s.tried, id) }));
}

/** True if the key was taken. */
export async function setKey(id: string, key: string): Promise<boolean> {
  const settings = await change(id, request<Settings>("ai.key.set", { service: id, key }));
  if (!settings) return false;
  takePreferences(settings);
  await check(id);
  return true;
}

export async function removeKey(id: string): Promise<void> {
  const settings = await change(id, request<Settings>("ai.key.remove", { service: id }));
  if (!settings) return;
  takePreferences(settings);
  await check(id);
}
