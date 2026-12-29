/** What a person agreed to send in this project, and the way to take it back. */
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import type { Needs } from "../generated/Needs";
import { useT } from "../i18n";
import { Button } from "../parts";

/** Takes back every agreement for a recipient at an address; there can be older ones for fewer kinds of data. */
export function TakeBack({ recipient, address }: { recipient: string; address: string }) {
  const t = useT();
  const own = useAll("consent").filter(c => c.recipient === recipient && c.address === address);
  if (own.length === 0) return null;
  const takeBack = async () => {
    for (const { id } of own) await attempt(run("consent.withdraw", { consent: id }));
  };
  return (
    <Button
      small
      aria-label={t("ai.takeBackFrom", { who: `${recipient}, ${address}` })}
      onPress={() => void takeBack()}
    >
      {t("ai.takeBack")}
    </Button>
  );
}

/** Agreements for other services and for programs from outside: they hold as well, though nothing on this page uses them. */
export function OtherAgreements({ besides }: { besides: Needs | null }) {
  const t = useT();
  const others = new Map(
    useAll("consent")
      .filter(c => c.recipient !== besides?.recipient || c.address !== besides.address)
      .map(c => [`${c.recipient}, ${c.address}`, c] as const),
  );
  if (!besides || others.size === 0) return null;
  return (
    <section>
      <h3>{t("ai.otherAgreements")}</h3>
      <ul className="ai-agreements">
        {[...others].map(([name, c]) => (
          <li key={name}>
            {name} <TakeBack recipient={c.recipient} address={c.address} />
          </li>
        ))}
      </ul>
    </section>
  );
}
