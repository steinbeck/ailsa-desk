---
title: Die Atome
order: 4
places: atoms
words: Wasserstoff, Hybridisierung, CH, CH2, CH3, Summenformel, Bilanz, Bindung, MULT, BOND, DBE, Multiplizität, Wertigkeit, Valenz, Ladung, Salz, Ion, Nitro, N-Oxid, Sulfon, Sulfoxid, Phosphat, gleichwertig, äquivalent, Symmetrie
---
Die Liste links ist das Rückgrat des Falls. Jedes Atom heißt nach seiner Verschiebung, denn die siehst Du im Spektrum. Die kleinen Namen (C1, O2) stehen im Verlauf und in der LSD-Eingabe.

Jede Zeile zeigt Wasserstoffe, Hybridisierung, feste Bindungen und die Zahl der HMBC-Partner. Zweifelhafte Partner, zurückgehalten als Rauschen oder mit weniger als einem Zehntel des stärksten Signals, stehen hinter einem Plus: *5+2*. Ein Ausrufezeichen sagt, dass eine Methylgruppe mehr als vier Partner hat. Mindestens einer davon muss dann weiter als drei Bindungen entfernt sein.

## Offenlassen, was Du nicht weißt

Öffne ein Atom mit dem Knopf am Ende seiner Zeile oder mit Tab und Enter. Du kannst mehrere Wasserstoffzahlen oder Hybridisierungen zugleich auswählen. Das Atom bekommt dann einen gestrichelten Rahmen, und die Suche probiert jede Kombination, die zur Summenformel passt. Das kostet Zeit, schließt aber die richtige Struktur nicht aus.

Unter jeder Auswahl steht, warum die App sie vorgeschlagen hat. Nur was Du änderst, wird zu Deiner Entscheidung; ein neuer Name ändert sonst nichts.

## Sulfone, Nitrogruppen, Phosphate

¹H- und ¹³C-Spektren zeigen nicht, wie viele Bindungen ein Schwefel, Stickstoff oder Phosphor hat. Die App behandelt die Zahl der Bindungen deshalb wie die Zahl der Wasserstoffe: Du kannst sie eintragen oder offenlassen.

| | Üblich | Andere |
|---|---|---|
| S | 2: Thiol, Thioether, Thiophen | 4: Sulfoxid; 6: Sulfon, Sulfonamid, Sulfat |
| N | 3: Amin, Amid, Imin, Pyridin | 5: Nitrogruppe, N-Oxid, beide als N=O gezählt |
| P | 3: Phosphan, Phosphit | 5: Phosphat, Phosphonat, Phosphanoxid |

In der Liste steht **S(II/IV/VI)** für eine offene Frage und **S(VI)** für eine Antwort. Lässt die Summenformel eine andere Zahl zu und hat niemand etwas gesagt, nimmt die App die übliche, fragt Dich oben danach und wiederholt es unter *Zweifel*. Andere Gruppen, etwa Azide, brauchen Ladungen.

## Salze und Ionen

Gib nur die Formel des Ions ein, die Ladung am Ende: C5H14NO+ für Cholin, C2H3O2- für Acetat, C4H4O4 2- für eine doppelte Ladung. Das Gegenion gehört nicht dazu. Sag dann, welches Atom die Ladung trägt. Ein N⁺ hat vier Bindungen, ein O⁻ eine.

## Gleichwertige Atome

Teilen sich mehrere Atome durch Symmetrie ein Signal, trag ihre Zahl im Formular eines davon ein. Die anderen haben dann seine Verschiebung, seine Wasserstoffe und seine Korrelationen. Liegen zwei Atome nur zufällig auf einer Linie, öffne die Linie mit dem Werkzeug **Zuordnen** und drücke beim zweiten Atom **auch**.

## Eine Bindung festlegen

1. Klicke auf das erste Atom.
2. Klicke mit gehaltener Strg-, Cmd- oder Umschalttaste auf das zweite. Mit der Tastatur: Strg oder Cmd und Enter.
3. Drücke unter der Liste **Beide Atome verbinden**.

Typisch ist ein C=O, dessen Verschiebung keinen Zweifel lässt. Eine festgelegte Bindung ist eine Annahme wie jede andere; sie steht im Verlauf und lässt sich zurücknehmen.

## Bilanz

Unter der Liste liest Du, ob Atome und Wasserstoffe zusammen die Summenformel ergeben und wie viele [Doppelbindungsäquivalente](glossary.md#dbe) sie hat. Solange etwas fehlt, sagt eine Zahl von Strukturen wenig. Die App sagt auch, wenn die Hybridisierungen mehr Doppelbindungen verlangen, als die Formel zulässt, oder wenn einem sp²-Atom der Partner fehlt. Die zusätzlichen Doppelbindungen von Sulfonen, Nitrogruppen und Phosphaten zählen nicht zu den Doppelbindungsäquivalenten.
