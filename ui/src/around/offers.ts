/** The connections to AI services in the order we recommend them, with a sentence on what each takes and costs. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { usePreferences } from "../core/preferences";
import type { AiOffer } from "../generated/AiOffer";

/** Null until the core has answered. */
export function useOffers(): AiOffer[] | null {
  const services = usePreferences(s => s.ai.services);
  const [offers, setOffers] = useState<AiOffer[] | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the core reads the settings itself; they say when to ask again
  useEffect(() => {
    let current = true;
    request<AiOffer[]>("ai.services").then(
      list => current && setOffers(list),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [services]);
  return offers;
}
