---
title: Spektren ansehen
order: 3
places: spectra
words: Zoom, Mausrad, Kontur, Höhenlinien, Intensität, Phase, .ph, apk, abs, Basislinie, Referenz, Signale auswählen, peak picking, Lösungsmittel, Schnitt, Verarbeitung, Fadenkreuz
---
Wähle ein Spektrum mit den Knöpfen darüber. Mit gehaltener Strg-, Cmd- oder Umschalttaste erscheint ein zweites daneben. Das Fadenkreuz läuft durch alle Spektren mit demselben Kern.

| Um | tust Du dies |
|---|---|
| zu vergrößern | einen Kasten aufziehen |
| einen Schritt zurückzugehen | doppelklicken |
| alles zu sehen | `F` |
| schwache Signale zu zeigen | Mausrad, oder `+` und `-` |
| am Zeiger zu zoomen | Strg oder Cmd und Mausrad, oder zwei Finger spreizen |
| ohne Maus zu zoomen | `Z`, mit Umschalt wieder hinaus |
| zu verschieben | mit der rechten Taste ziehen, mit zwei Fingern seitwärts wischen, oder Pfeiltasten |

Wenn Du CcpNmr gewohnt bist, kann das Mausrad auch zoomen: [Maus und Tasten](action:keys).

## Ein Bild sichern

**Bild…** am Kopf eines Spektrums sichert es so, wie es dort steht: derselbe Ausschnitt, dieselben Höhenlinien oder dieselbe Vergrößerung, mit Achsen und Markierungen. SVG bleibt in jeder Größe scharf und lässt sich bearbeiten; PNG ist 3000 Pixel breit. Spektren, die übereinander liegen, werden untereinander gezeichnet. Alle Spektren stehen auch unter **Sichern…** im [Bericht](report.md).

## Signale

Mit dem Werkzeug **Signale** (`K`) setzt ein Klick das nächste Maximum, mit Umschalt genau die angeklickte Stelle; Ziehen wählt alles im Kasten aus. Linien des Lösungsmittels werden erkannt und durchgestrichen. Sie bleiben sichtbar und zählen nicht mit.

Die Zahl neben einem Signal sagt, das Wievielfache des Rauschens es hoch ist. Unter etwa 10 verdient es Misstrauen. Eine hohe Zahl macht eine Korrelation aber noch nicht richtig.

In 2D-Spektren sind durchgezogene Kreise verwendete Korrelationen, gestrichelte zurückgehaltene, gepunktete dürfen weiter reichen. Siehe [Korrelationen](correlations.md).

## Verarbeitung

Zuerst siehst Du das Spektrum so, wie es am Spektrometer verarbeitet wurde. **Einzelheiten** öffnet daneben die Verarbeitung: eine andere Fassung aus dem Ordner oder eine eigene aus den Rohdaten, mit Fensterfunktion, Phase und Basislinie. Die Rohdaten bleiben, wie sie sind.

Mit **Referenz** (`R`) klickst Du auf ein Signal und gibst ein, wo es liegen soll. Alle Spektren mit diesem Kern können folgen.

## Echte Auflösung

Ein 2D-Spektrum hat in ¹³C meist viel weniger gemessene Punkte, als sein Bild vermuten lässt. Kohlenstoffe, die näher als etwa 1 bis 2 ppm beieinanderliegen, lassen sich im HMBC oft nicht unterscheiden. Die App sagt dann, dass eine Korrelation zu mehreren Atomen passt, statt eines auszuwählen.
