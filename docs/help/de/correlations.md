---
title: Korrelationen und wie sicher sie sind
order: 5
places: links
words: HMBC, COSY, zurückhalten, vier Bindungen, Fernkopplung, 4J, ELIM, Artefakt, Satellit, mehrdeutig, Kreuztabelle, gestrichelt, gepunktet
---
Zeilen sind Kohlenstoffe, Spalten sind Protonen. Jedes Feld ist der Ort, an dem ein Kreuzsignal läge; so siehst Du auch, was fehlt.

## Die Strichart sagt, wie sicher etwas ist

| Zeichen | Bedeutung |
|---|---|
| gefüllter Kreis | verwendet: zwei oder drei Bindungen |
| gestrichelter Kreis | zurückgehalten: gesehen, aber nicht verwendet |
| gepunkteter Kreis | verwendet, darf bis zu vier Bindungen reichen |
| durchgestrichen | verworfen, zum Beispiel ein Satellit |
| Ring mit Punkt | passt zu mehreren Atomen, eines davon ist gemeint |
| Balken unten | COSY, gestrichelt, wenn zurückgehalten |
| schräge Linie | der Kohlenstoff, der dieses Proton trägt (HSQC) |

Dieselben Stricharten gelten in den Spektren.

## Eine Korrelation ändern

Klicke auf ein Feld; die Knöpfe unten sagen, was Du tun kannst. Das gilt für HMBC, COSY und HSQC gleichermaßen. Liegen mehrere in einem Feld, nimmt der nächste Klick die nächste. Mit der Tastatur: Pfeiltasten zum Bewegen, `U` verwendet, `H` hält zurück, `X` verwirft. In einem leeren Feld fügt `U` eine Korrelation hinzu, ein Doppelklick tut dasselbe.

Du kannst einen **Grund** angeben, bevor Du einen Knopf drückst oder danach. Er steht bei der Korrelation, im Verlauf und im Bericht. Was gemessen wurde, bleibt daneben stehen.

Im Spektrum gelten dieselben Tasten für ein ausgewähltes Kreuzsignal; auch die rechte Maustaste bietet sie an, auf Wunsch mit einem Grund.

## Tabelle oder Liste

**Liste** zeigt alle Korrelationen untereinander: Signal, Atome, Zustand und woher jede kommt. Ein Klick auf einen Spaltenkopf sortiert, ein zweiter dreht die Reihenfolge um. Die Pfeiltasten gehen von Zeile zu Zeile, Enter wählt aus, mit Umschalt mehrere.

Was Du auswählst, ist überall markiert: in der Tabelle, in der Struktur und in jedem Spektrum an den Verschiebungen seiner Atome.

## Schwach oder zweifelhaft?

HMBC-Kopplungen über vier Bindungen kommen vor, vor allem in Aromaten, entlang von Doppelbindungen und in W-förmigen Ketten. Sie sehen aus wie jedes andere Kreuzsignal. Verwendest Du eine davon als gewöhnliche Korrelation, ist die richtige Struktur weg.

- **Zurückhalten**, wenn Du es nicht weißt. Du verlierst Information, aber es geht nichts schief. Die App tut das von selbst bei Kreuzsignalen, die gegenüber dem stärksten desselben Protons schwach sind.
- **Vier Bindungen zulassen**, wenn das Signal echt ist, aber sonst nicht passt. Dann sagt es immer noch, dass die beiden Atome nah beieinanderliegen. Das ist oft mehr wert, als es zu löschen.
- **Verwerfen** nur, was gar keine Korrelation ist.

Die Ansicht [Zweifel](doubts.md) zeigt, was bei jeder Wahl bliebe.
