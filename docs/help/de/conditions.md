---
title: Bedingungen der Suche
order: 10
places: conditions
words: Fragment, Teilstruktur, Nachbar, Regel, Bindung, Ring, Bredt, Surge, LSD-Eingabe, PROP, LIST, DEFF, GOODLIST, BADLIST, Skelett, Terpen, SMILES, SMARTS
---
Neben den Korrelationen kannst Du mehr von einer Struktur verlangen. Das Fenster mit [den Bedingungen](action:conditions.rules) öffnest Du aus **Was übrig bleibt**. Neben jeder Bedingung steht, wie viele Strukturen es ohne sie gäbe. Passt nichts mehr, fallen die Bedingungen auf, ohne die noch etwas passen würde.

Eine Bedingung ist eine Annahme. Schreib dazu, worauf sie beruht; der Grund bleibt bei ihr und steht im Verlauf.

## Regeln über Nachbarn

Eine Regel ist ein Satz: *C13 hat genau einen CH-Nachbarn*. Sie hilft, wenn ein Multiplett sagt, wie viele Nachbarn es gibt, aber nicht, welche.

## Fragmente

[Ein Fragment](action:conditions.fragments) ist ein Stück, das jede Struktur enthalten muss oder nicht enthalten darf. Es gibt drei Wege dorthin:

- **Nimm es** aus der Liste der Bausteine. Die Terpenskelette darin bringt [LSD](glossary.md#lsd) mit.
- **Schreib es** als SMILES oder einfaches SMARTS: `CC(=O)O`, `[CH3]c1ccccc1`, `C~N`. Ein `C` steht für jeden Kohlenstoff, gleich wie viele Wasserstoffe er trägt.
- **Zeichne es**. Wähle ein Werkzeug und klicke, oder zieh eine Bindung aus einem Atom heraus. Alles geht auch mit der Tastatur; **Tasten** unter der Zeichnung sagt, wie.

Was Du nicht weißt, bleibt offen. Ein Atom ohne Angabe darf beliebig viele Wasserstoffe tragen, eine gepunktete Bindung darf jede Ordnung haben, und `*` ist jedes Element. Weißt Du, zu welchem Signal ein Atom gehört, dann wähle das Atom und sag es unter **Dieses Atom ist**. Das schließt oft mehr aus als das Fragment selbst.

Ein aromatischer Ring ist einer, in dem sechs Elektronen umlaufen, wie in Benzol, Furan oder Pyridon. Azulen und Verwandte werden nicht erkannt; zeichne sie mit beliebigen Bindungen.

Bist Du nicht sicher, dann schalte das Fragment aus und vergleiche die Zahlen.

## Engine und Grenzen

LSD benutzt alles, was Du einträgst. Surge zählt alle Isomere einer Summenformel auf und kennt keine Korrelationen; es zeigt, wie groß der Heuhaufen ist. Unter [Suche](action:conditions.search) findest Du auch Zeit, Zahl der Lösungen, Fernkopplungen und Ringe.

## Die LSD-Eingabe

[Die Eingabe](action:conditions.input) wird nach jedem Schritt neu geschrieben. Jede Zeile sagt, von welchem Eintrag sie kommt. Änderst Du den Text selbst, nimmt die Suche Deinen Text und sonst nichts, und die App kann nicht mehr sagen, ob eine Struktur zu Deinen Einträgen passt. Ein Druck führt zurück.
