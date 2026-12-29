# Deine erste Struktur in zehn Minuten

Du beginnst mit sechs Spektren eines echten Naturstoffs und endest mit einer Struktur, den Gründen dafür und einem Bericht. Die Spektren
bringt die App mit. Du brauchst weder eigene Daten noch ein Konto, und nichts verlässt Deinen Rechner.

**Fett** gesetzte Wörter stehen genau so auf dem Schirm, wenn Dein System auf Deutsch eingestellt ist. Sonst nimm die englische Seite:
[Your first structure in ten minutes](first-structure.md). Die Bilder zeigen
die englische Oberfläche.

## 1. Installieren und starten

Lade die Datei für Dein System von der [Seite mit den Fassungen](https://github.com/steinbeck/ailsa-desk/releases) und öffne sie, wie es unter
[Installing](install.md) steht (auf Englisch). macOS und Windows werden warnen, denn die Pakete sind noch nicht signiert; dort steht auch,
wie Du die Datei vorher prüfst.

- **Du siehst:** ein Fenster mit der Frage **Welche Struktur passt zu Deinen Spektren?**
- **Wenn nicht:** Der allererste Start auf einem Mac kann einige Sekunden dauern. Sperrt das System die App, sieh noch einmal unter
  [Installing](install.md) nach.

## 2. Das Beispiel öffnen

Drücke **Beispiel ausprobieren**. Unter der obersten Zeile erscheint eine Tour. Sie erklärt mehr als diese Seite und geht denselben Weg; magst Du
sie lieber, folge ihr und lies hier nur nach, was Dir fehlt. Für diese Seite drücke das Kreuz an ihrem rechten Ende (**Tour verlassen**).

- **Du siehst:** sechs Knöpfe über dem Spektrum, **1H**, **13C**, **DEPT-135**, **COSY**, **HSQC** und **HMBC**. Ganz oben fragt eine Zeile
  **Wie lautet die Summenformel?** Dort steht von nun an immer der nächste Schritt.
- **Wenn nicht:** Steht auf der Startseite **Von vorn** statt **Beispiel ausprobieren**, warst Du schon einmal hier. Drücke dann das.

## 3. Die Summenformel eingeben

Klicke in das Feld oben links, tippe `C14H18O2` und drücke Enter.

- **Du siehst:** unten links **6 Doppelbindungsäquivalente**. Ringe und Doppelbindungen müssen zusammen sechs ergeben.
- **Wenn nicht:** Weicht die Zahl ab, suche nach einem Tippfehler, etwa einer Null statt des Buchstabens O.

## 4. Sagen, welche Linien Signale sind

Drücke **Ab 8 × Rauschen auswählen** in der obersten Zeile. Im 13C-Spektrum steht nun über jeder Linie ihre Verschiebung. Das Lösungsmittel bei
77 ppm wird erkannt und durchgestrichen.

Die App zählt jetzt 15 Signale für 14 Kohlenstoffe. Eines ist zu viel. Drücke **Ansehen**: Das Spektrum zeigt das schwächste bei 29.71 ppm. Es
ist kaum mehr als ein Buckel neben seinen Nachbarn. In CDCl₃ zeigt sich dort Fett aus Glasgeräten. Drücke **29.71 ist Verunreinigung**.

![Das 13C-Spektrum zwischen 27 und 34 ppm: drei hohe Linien und, rot markiert, eine winzige bei 29.7 ppm. Die oberste Zeile fragt, welche Signale nicht zur Substanz gehören. Die Oberfläche ist auf Englisch.](images/first-signals-light.webp)

- **Du siehst:** **14 Signale für 14 Kohlenstoffe. Was für ein Kohlenstoff ist jeder?**
- **Wenn nicht:** Der Pfeil oben links nimmt einen Schritt nach dem anderen zurück (Strg+Z, auf dem Mac ⌘Z).

Bei eigenen Daten sieh hier zweimal hin. Auch Kohlenstoffe ohne Wasserstoff sind schwach, und wer einen davon Verunreinigung nennt, schließt
die richtige Struktur aus.

## 5. Atome und Korrelationen vorschlagen lassen

Drücke dreimal den Knopf in der obersten Zeile und sieh jedes Mal nach, was sich ändert:

| Drücke | Was geschieht |
|---|---|
| **Atome vorschlagen** | Links stehen 16 Atome, benannt nach ihrer Verschiebung, mit ihren Wasserstoffen. Ein gestrichelter Rahmen heißt: offen gelassen. |
| **Korrelationen aus COSY vorschlagen** | welche Protonen Nachbarn sind |
| **Korrelationen aus HMBC vorschlagen** | welche Kohlenstoffe zwei oder drei Bindungen von einem Proton entfernt liegen; um die Kreuzsignale erscheinen Kreise |

Nach jedem Druck läuft rechts die Suche neu. Zwischen COSY und HMBC findet sie Hunderte Strukturen und hört an einer Grenze auf. Was dort
gezeichnet ist, bedeutet noch nichts; das HMBC fehlt ja noch.

![Das HMBC-Spektrum mit Kreisen um die Kreuzsignale; links die Atome; rechts sieben Strukturen, die erste gezeichnet. Die Oberfläche ist auf Englisch.](images/spectra-light.webp)

- **Du siehst:** rechts **7 Strukturen**, die erste mit **1.9 ppm im Mittel**. So weit liegen die vorhergesagten 13C-Verschiebungen von den
  gemessenen entfernt. Durchgezogene Kreise sind verwendete Korrelationen; gestrichelte sind zurückgehalten, weil sie schwach oder zweifelhaft sind.
- **Wenn nicht:** Warte, bis **Suche läuft…** verschwunden ist. Bleibt die Zahl eine andere, war ein Schritt davor ein anderer: Vergleiche die
  Liste unter **Verlauf** unten rechts und nimm Schritte zurück, bis beide übereinstimmen.

## 6. Dazugeben, was Du weißt

Die Suche kennt keine Verschiebungen. Dass 199.95 ppm ein Keton ist, siehst Du sofort, sie weiß es nicht. Die oberste Zeile fragt
**Ist 199.95 ppm ein C=O?** Drücke **Ja, mit O1 verbinden**.

- **Du siehst:** **6 Strukturen**. Das sind alle, die zu Deinen Einträgen passen, keine Auswahl.
- **Wenn nicht:** Bei **Keine Struktur passt** ist ein Eintrag falsch oder zu streng. Nimm den letzten Schritt zurück.

## 7. Vergleichen

Drücke **Vergleichen** in der obersten Zeile.

- **Du siehst:** Kandidat 1 und Kandidat 2 nebeneinander, mit **1.9 ppm** und **7.0 ppm mittlere Abweichung**. Farbige Kreise markieren die
  Kohlenstoffe, deren Verschiebung nicht passt; bei Kandidat 2 sind es fünf, einer liegt um 24 ppm daneben.
- **Wenn nicht:** Sind Strukturen da, aber keine Abweichungen, läuft der Teil nicht, der Verschiebungen vorhersagt. Schließe die App und starte sie
  neu; hilft das nicht, sieh unter [Wenn etwas nicht geht](help/de/trouble.md) nach.

## 8. Zweifeln

Eine gute Zahl ist kein Beweis. Öffne in der Mitte **Zweifel** und drücke **Mit Fernkopplungen suchen**. Die App nimmt dann an, dass ein oder zwei
HMBC-Signale von Kopplungen über vier Bindungen stammen, egal welche, und sucht neu.

- **Du siehst:** unter **Wenn Kopplungen weiter reichen** eine kleine Tabelle: 6, 8 und 35 Strukturen, und jedes Mal ist der erste Kandidat
  **Derselbe.** Das Ergebnis hängt also nicht an dieser Annahme.
- **Wenn nicht:** Die Tabelle braucht einige Sekunden, bis sie gefüllt ist. Die Warnungen darüber sind normal. Lies sie wie die Fragen einer sorgfältigen
  Kollegin.

## 9. Einen Schluss ziehen

Drücke **Schluss ziehen…** oben rechts. Das Fenster **Was lässt sich sagen?** öffnet sich. **Diese Struktur passt am besten** ist gewählt, darunter
steht, worauf sich der Schluss stützt und was noch offen ist. Lies beide Listen und drücke **Schluss festhalten**.

![Das Fenster für den Schluss: vier mögliche Aussagen, die Struktur, eine Liste, worauf sie sich stützt, und eine, was noch offen ist. Die Oberfläche ist auf Englisch.](images/first-conclusion-light.webp)

- **Du siehst:** rechts **Dein Schluss** mit **Kandidat 1**. **Zurückziehen** nimmt ihn zurück.
- **Wenn nicht:** **Schluss ziehen…** gibt es erst, wenn eine Suche beendet ist.

## 10. Den Bericht mitnehmen

Öffne in der Mitte **Bericht**.

![Der Bericht: die Struktur mit dem einen Kohlenstoff, der abweicht, daneben Formel, Abweichung, Rang und Suche, darunter, worauf sich der Schluss stützt. Die Oberfläche ist auf Englisch.](images/first-report-light.webp)

- **Du siehst:** **Vorgeschlagene Struktur**, die Zeichnung, die Abweichung und darunter **Worauf es sich stützt** und **Was offen ist**. Klicke auf
  eine Aussage, um die Messung dahinter zu sehen.
- **Bericht als PDF…** sichert ihn, **Text für eine Zeitschrift…** schreibt die Daten so, wie Zeitschriften sie wollen, **Sichern…** bietet
  Strukturen und Daten in anderen Formaten.
- **Sichern als…** in der obersten Zeile bewahrt das ganze Projekt samt Spektren in einer Datei auf.

## Was Du jetzt hast und was nicht

Du hast die Konstitution der Verbindung: welches Atom an welches gebunden ist. Sie stimmt mit der veröffentlichten überein. Du hast nicht die
Konfiguration; diese Spektren zeigen sie nicht, und der Bericht sagt das. Zwei Dinge kamen von Dir und nicht aus einer Messung: dass die Linie bei
29.71 ppm eine Verunreinigung ist, und dass 199.95 ppm ein Keton ist. Beides steht im Verlauf und lässt sich jederzeit zurücknehmen.

## Wie es weitergeht

- **Eigene Daten:** Zieh den Ordner vom Spektrometer auf das Fenster. [Welche Dateien sich lesen lassen](file-formats.md) (auf Englisch), und
  [erste Schritte](help/de/start.md) mit dem, was Du brauchst.
- **Mehr verstehen:** Die Tour geht tiefer. Sie zeigt, wie eine einzige falsche Korrelation zu einer überzeugenden falschen Struktur führt.
- **Etwas war anders als auf dieser Seite?** Bitte [sag es uns](https://github.com/steinbeck/ailsa-desk/issues). So eine Seite taugt nur, wenn jeder
  Schritt stimmt.
