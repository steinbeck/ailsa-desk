/** Programs from outside that want to use the tools (Model Context Protocol), as the core reports them. */
import { create } from "zustand";
import { onEvent, request, run } from "../core/client";
import { attempt } from "../core/notice";
import type { Visitor } from "../generated/Visitor";

export const useVisitors = create<{ all: Visitor[] }>(() => ({ all: [] }));

onEvent(event => {
  if (event.event !== "visitor") return;
  const { visitor } = event;
  useVisitors.setState(s => ({ all: [...s.all.filter(v => v.name !== visitor.name), visitor] }));
});

// One may have knocked before the interface was there.
request<Visitor[]>("ai.visitors").then(
  all => useVisitors.setState({ all }),
  () => undefined,
);

/** Lets the program in, for this project. It is recorded like every agreement to send data. */
export async function admit({ needs }: Visitor): Promise<void> {
  if (!needs) return;
  const { recipient, address, kinds } = needs;
  await attempt(run("consent.give", { recipient, address, kinds }));
}

export async function decline({ name }: Visitor): Promise<void> {
  await attempt(request("ai.visitor.decline", { name }));
}
