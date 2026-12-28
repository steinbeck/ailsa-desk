---
title: Kandidaten vergleichen
order: 8
places: compare
words: Abweichung, Vorhersage, Verschiebung, MAE, Rangfolge, shiftpred, HOSE, Zuordnung, Vermutung, Hypothese, SMILES, InChI, trennen, gemeinsam, zu viele Lösungen, bevorzugen, verwerfen, nächstes Experiment
---
Wähle rechts mit **Vergleichen** zwei oder drei Kandidaten aus. Ohne Auswahl siehst Du die ersten zwei.

Oben in der Tabelle stehen die Kohlenstoffe, in denen sich die Kandidaten am meisten unterscheiden. Dort liegt die Frage, die zwischen ihnen entscheidet. Eine hier ausgewählte Zeile ist in allen Spektren markiert.

## Eine eigene Vermutung prüfen

Hast Du schon eine Struktur im Sinn? Schreib sie oben als SMILES oder InChI in das Feld und wähle **Prüfen**. Mit **Zeichnen** zeichnest Du sie stattdessen; hast Du vorher eine geprüft, beginnt die Zeichnung mit ihr. Die App sagt dann

- auf welchem Platz sie unter den Kandidaten steht, oder
- welche Einträge sie ausschließen, über wie viele Bindungen jede dieser Korrelationen in ihr ginge und wo das Signal liegt.

Ihre Abweichung von den ¹³C-Verschiebungen siehst Du in beiden Fällen. Passt sie besser zu den Verschiebungen als jeder Kandidat und spricht nur eine einzelne schwache Korrelation dagegen, dann sieh Dir zuerst dieses Signal an: Es kann eine Kopplung über vier Bindungen sein.

## Was zwei Strukturen trennt

Hinterlegt sind Bindungen, die nicht alle gezeigten Strukturen haben. Darunter stehen die Korrelationen, die die eine Struktur erklären kann und die andere nicht, mit der Zahl der Bindungen zwischen den beiden Kernen; **!** heißt außer Reichweite. Auch zurückgehaltene Korrelationen zählen hier: Sie wurden nicht vorgeschrieben, aber eine, die nur zu einer der Strukturen passt, ist ein Argument. **Signal zeigen** führt hin.

Lassen sich die Signale verschieden zuordnen, gehört die Zahl zur gezeichneten Zuordnung. Passt die Korrelation zu einer anderen, steht das dabei.

**Bevorzugen…** und **Verwerfen…** halten Dein Urteil mit seinem Grund fest. Es steht in der Liste der Kandidaten und im Bericht und entfernt nichts.

## Viele Kandidaten

**Alle** fasst sie zusammen. In der Zeichnung sind durchgezogene Bindungen in jedem Kandidaten, gestrichelte nur in manchen. Darunter stehen die Korrelationen, die die Kandidaten am besten trennen würden, mit der Zahl derer, die wegfielen. **Dort nachsehen** zeigt die Stelle im Spektrum. Ist da ein Signal, trag es ein; ist da keines, schließt das nichts sicher aus.

Viele Kandidaten mit einem Ring aus drei oder vier Atomen? Spricht nichts dafür, kannst Du solche Ringe unter [Weitere Bedingungen](action:conditions.search) verbieten.

## Was die Abweichung bedeutet

Die App sagt für jeden Kohlenstoff jedes Kandidaten die ¹³C-Verschiebung vorher und vergleicht sie mit Deiner. Sieh zuerst auf die mittlere Abweichung, dann auf die größte: Ein einzelner Kohlenstoff, der 20 ppm danebenliegt, spricht gegen eine Struktur, auch wenn das Mittel gut aussieht.

- Unterschiede von wenigen Zehntel ppm zwischen zwei Kandidaten entscheiden nichts. Die App sagt das, wo es zutrifft.
- In seltenen Umgebungen ist die Vorhersage weniger verlässlich, etwa bei kleinen Ringen, ungewöhnlichen Heteroatomen oder Metallen.
- Stereochemie kennt sie nicht.

Verschiebungen ordnen die Kandidaten, sie beweisen keinen. Such nach einer gemessenen Korrelation, die zu einem Kandidaten passt und dem anderen widerspricht.
