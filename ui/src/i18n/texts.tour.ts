/** The tour through the example. Each step explains one thing about finding structures and one about the app. */
import { define } from "./define";

export const tour = define({
  "tour.name": { en: "Tour through the example", de: "Tour durch das Beispiel" },
  "tour.projectTitle": { en: "Example", de: "Beispiel" },
  "tour.place": { en: "Step {n} of {m}", de: "Schritt {n} von {m}" },
  "tour.next": { en: "Continue", de: "Weiter" },
  "tour.back": { en: "Back", de: "Zurück" },
  "tour.doIt": { en: "Do it for me", de: "Für mich erledigen" },
  "tour.stop": { en: "Leave the tour", de: "Tour verlassen" },
  "tour.finish": { en: "Finish", de: "Fertig" },
  "tour.start": { en: "Tour: solve an example in ten minutes", de: "Tour: ein Beispiel in zehn Minuten lösen" },
  "tour.resume": { en: "Continue the tour", de: "Tour fortsetzen" },
  "tour.again": { en: "From the beginning", de: "Von vorn" },
  "tour.left": {
    en: "You can continue the tour at any time: Help menu, or the search for actions.",
    de: "Du kannst die Tour jederzeit fortsetzen: im Menü Hilfe oder über die Suche nach Handlungen.",
  },

  "tour.formula.title": { en: "Start with the formula", de: "Mit der Summenformel anfangen" },
  "tour.formula.about": {
    en: "A natural product in CDCl₃, measured with ¹H, ¹³C, DEPT-135, COSY, HSQC and HMBC. Its formula is known, C₁₄H₁₈O₂, and already tells how many rings and double bonds there must be.",
    de: "Ein Naturstoff in CDCl₃, gemessen mit ¹H, ¹³C, DEPT-135, COSY, HSQC und HMBC. Die Summenformel C₁₄H₁₈O₂ ist bekannt und sagt schon, wie viele Ringe und Doppelbindungen es geben muss.",
  },
  "tour.formula.do": {
    en: "Type C14H18O2 into the field on the left and press Enter.",
    de: "Tippe C14H18O2 in das Feld links und drücke Enter.",
  },
  "tour.formula.done": {
    en: "Bottom left it says 6 double bond equivalents: rings and double bonds together make six.",
    de: "Links unten stehen 6 Doppelbindungsäquivalente: Ringe und Doppelbindungen ergeben zusammen sechs.",
  },

  "tour.pick.title": { en: "Count the carbons", de: "Kohlenstoffe zählen" },
  "tour.pick.about": {
    en: "Every carbon with surroundings of its own gives one line in the ¹³C spectrum. Fourteen are expected. The tall lines at 77 ppm are the solvent.",
    de: "Jeder Kohlenstoff mit eigener Umgebung gibt im ¹³C-Spektrum eine Linie. Vierzehn sind zu erwarten. Die hohen Linien bei 77 ppm sind das Lösungsmittel.",
  },
  "tour.pick.do": {
    en: "Press “Pick above 8 × noise”: everything clearly higher than the noise.",
    de: "Drücke „Ab 8 × Rauschen auswählen“: alles, was deutlich höher ist als das Rauschen.",
  },
  "tour.pick.done": {
    en: "The solvent lines are struck through. They stay visible and do not count.",
    de: "Die Lösungsmittellinien sind durchgestrichen. Sie bleiben sichtbar und zählen nicht mit.",
  },

  "tour.impurity.title": { en: "One line too many", de: "Eine Linie zu viel" },
  "tour.impurity.about": {
    en: "15 signals, but only 14 carbons. The weakest line lies at 29.71 ppm, where grease from glassware shows up in CDCl₃, and is far smaller than its neighbours.",
    de: "15 Signale, aber nur 14 Kohlenstoffe. Die schwächste Linie liegt bei 29.71 ppm, wo in CDCl₃ Schlifffett erscheint, und ist viel kleiner als ihre Nachbarn.",
  },
  "tour.impurity.do": {
    en: "Press “Look at them” to see it, then “29.71 is impurity”.",
    de: "Drücke „Ansehen“, um sie zu sehen, dann „29.71 ist Verunreinigung“.",
  },
  "tour.impurity.done": {
    en: "14 signals for 14 carbons. If you change your mind later: every step stands in the record on the right and can be taken back there.",
    de: "14 Signale für 14 Kohlenstoffe. Falls Du es Dir anders überlegst: Jeder Schritt steht rechts im Verlauf und lässt sich dort zurücknehmen.",
  },

  "tour.atoms.title": { en: "How many hydrogens on each carbon?", de: "Wie viele Wasserstoffe an jedem Kohlenstoff?" },
  "tour.atoms.about": {
    en: "In DEPT-135, CH and CH₃ point up, CH₂ point down, and carbons without hydrogen are missing. HSQC says which proton sits on which carbon.",
    de: "Im DEPT-135 zeigen CH und CH₃ nach oben, CH₂ nach unten, und Kohlenstoffe ohne Wasserstoff fehlen. Das HSQC sagt, welches Proton an welchem Kohlenstoff sitzt.",
  },
  "tour.atoms.do": { en: "Press “Propose atoms”.", de: "Drücke „Atome vorschlagen“." },
  "tour.atoms.done": {
    en: "Each atom is named by its shift. A dashed frame means that something is left open; the search then tries every possibility that fits the formula.",
    de: "Jedes Atom heißt nach seiner Verschiebung. Ein gestrichelter Rahmen heißt: Hier ist etwas offen. Die Suche probiert dann jede Möglichkeit, die zur Formel passt.",
  },

  "tour.cosy.title": { en: "Which protons are neighbours?", de: "Welche Protonen sind Nachbarn?" },
  "tour.cosy.about": {
    en: "A cross-peak in the COSY joins protons on neighbouring carbons. Weak ones may also reach over four bonds.",
    de: "Ein Kreuzsignal im COSY verbindet Protonen an benachbarten Kohlenstoffen. Schwache können auch über vier Bindungen reichen.",
  },
  "tour.cosy.do": {
    en: "Press “Propose correlations from COSY”.",
    de: "Drücke „Korrelationen aus COSY vorschlagen“.",
  },
  "tour.cosy.done": {
    en: "{n} ⟨correlation|correlations⟩, {held} of them held back. In the spectrum they have dashed circles: seen and remembered, but not used.",
    de: "{n} ⟨Korrelation|Korrelationen⟩, {held} davon zurückgehalten. Im Spektrum haben sie gestrichelte Kreise: gesehen und gemerkt, aber nicht verwendet.",
  },

  "tour.hmbc.title": { en: "The long view: HMBC", de: "Der weite Blick: HMBC" },
  "tour.hmbc.about": {
    en: "HMBC shows which carbons lie two or three bonds from a proton. It joins the pieces, even across carbons without hydrogen. It is also where most mistakes begin, because some couplings reach over four bonds and look just the same.",
    de: "Das HMBC zeigt, welche Kohlenstoffe zwei oder drei Bindungen von einem Proton entfernt sind. Es verbindet die Bruchstücke, auch über Kohlenstoffe ohne Wasserstoff hinweg. Hier beginnen auch die meisten Fehler, denn manche Kopplungen reichen über vier Bindungen und sehen genauso aus.",
  },
  "tour.hmbc.do": {
    en: "Press “Propose correlations from HMBC”.",
    de: "Drücke „Korrelationen aus HMBC vorschlagen“.",
  },
  "tour.hmbc.done": {
    en: "On the right: {n} ⟨structure. This is all that fits|structures. These are all that fit⟩ your entries, not a selection. From now on they are counted again after every step.",
    de: "Rechts steht: {n} ⟨Struktur|Strukturen⟩. Mehr passt nicht zu Deinen Einträgen, es ist keine Auswahl. Ab jetzt wird nach jedem Schritt neu gezählt.",
  },

  "tour.carbonyl.title": { en: "Tell the search what you know", de: "Der Suche sagen, was Du weißt" },
  "tour.carbonyl.about": {
    en: "The search knows the formula, the hydrogens and the correlations, but no shifts. That 199.95 ppm is a ketone is obvious to you and unknown to it.",
    de: "Die Suche kennt Formel, Wasserstoffe und Korrelationen, aber keine Verschiebungen. Dass 199.95 ppm ein Keton ist, siehst Du sofort; sie weiß es nicht.",
  },
  "tour.carbonyl.do": { en: "Press “Yes, bond it to O1”.", de: "Drücke „Ja, mit O1 verbinden“." },
  "tour.carbonyl.done": {
    en: "{n} ⟨structure|structures⟩. Here the correlations had already said as much. With fewer of them, this one sentence often removes most candidates.",
    de: "{n} ⟨Struktur|Strukturen⟩. Hier hatten die Korrelationen das schon gesagt. Gibt es weniger davon, fallen durch diesen einen Satz oft die meisten Kandidaten weg.",
  },

  "tour.oxygen.title": { en: "Where is the second oxygen?", de: "Wo ist der zweite Sauerstoff?" },
  "tour.oxygen.about": {
    en: "163, 143, 117 and 107 ppm are the pattern of a furan: two sp² carbons next to oxygen, two further away. You judge that by experience, so it becomes an entry of yours that can be taken back.",
    de: "163, 143, 117 und 107 ppm sind das Muster eines Furans: zwei sp²-Kohlenstoffe neben Sauerstoff, zwei weiter weg. Das beurteilst Du aus Erfahrung, also wird es ein Eintrag von Dir, der sich zurücknehmen lässt.",
  },
  "tour.oxygen.do": {
    en: "Click 142.80 in the list, then O2 with Ctrl or Cmd held, and press “Bond the two atoms” below the list. Then the same with 163.11 and O2.",
    de: "Klicke in der Liste auf 142.80, dann mit gehaltener Strg- oder Cmd-Taste auf O2, und drücke unter der Liste „Beide Atome verbinden“. Danach dasselbe mit 163.11 und O2.",
  },
  "tour.oxygen.done": {
    en: "{n} ⟨structure is|structures are⟩ left. Your judgement did that, and the record says so.",
    de: "Übrig: {n} ⟨Struktur|Strukturen⟩. Das hat Dein Urteil bewirkt, und so steht es im Verlauf.",
  },

  "tour.compare.title": { en: "What separates the last two?", de: "Was trennt die letzten zwei?" },
  "tour.compare.about": {
    en: "Both are sound chemistry. They differ in one point: at which carbon of the furan the C=O sits. For each the app predicts the ¹³C shifts and shows how far each atom is off.",
    de: "Beide sind chemisch vernünftig. Sie unterscheiden sich in einem Punkt: an welchem Kohlenstoff des Furans das C=O sitzt. Zu jeder sagt die App die ¹³C-Verschiebungen vorher und zeigt für jedes Atom die Abweichung.",
  },
  "tour.compare.do": { en: "Open “Compare” in the middle.", de: "Öffne in der Mitte „Vergleich“." },
  "tour.compare.done": {
    en: "On average {best} ppm off against {second} ppm, and one carbon of the second by {largest} ppm. That speaks for the first. But a prediction is not a measurement. Does a peak decide it?",
    de: "Im Mittel {best} ppm Abweichung gegen {second} ppm, und ein Kohlenstoff der zweiten liegt um {largest} ppm daneben. Das spricht für die erste. Aber eine Vorhersage ist keine Messung. Entscheidet es ein Signal?",
  },

  "tour.trap.title": { en: "A convincing mistake", de: "Ein überzeugender Irrtum" },
  "tour.trap.about": {
    en: "Among the correlations held back is 107.20 with the protons at 2.67, clearly above the noise. It is tempting to use it. Try what happens.",
    de: "Unter den zurückgehaltenen Korrelationen ist 107.20 mit den Protonen bei 2.67, deutlich über dem Rauschen. Es ist verlockend, sie zu verwenden. Probiere, was geschieht.",
  },
  "tour.trap.do": {
    en: "Open “Correlations”, click the dashed circle in row 107.20 below “2.85 2.67”, and press “Use” at the bottom.",
    de: "Öffne „Korrelationen“, klicke auf den gestrichelten Kreis in Zeile 107.20 unter „2.85 2.67“ und drücke unten „Verwenden“.",
  },
  "tour.trap.done": {
    en: "Exactly 1 structure. It looks like the end of the case, and it is the wrong one: {mean} ppm off on average, {largest} ppm at one carbon. The app objects on the right. One structure is no proof. It only says that all others contradict an entry, and an entry can be wrong.",
    de: "Genau 1 Struktur. Das sieht nach dem Ende des Falls aus, und es ist die falsche: im Mittel {mean} ppm daneben, an einem Kohlenstoff {largest} ppm. Rechts erhebt die App Einspruch. Eine einzige Struktur ist kein Beweis. Sie sagt nur, dass alle anderen einem Eintrag widersprechen, und ein Eintrag kann falsch sein.",
  },

  "tour.undo.title": { en: "Take it back", de: "Zurücknehmen" },
  "tour.undo.about": {
    en: "This coupling runs over four bonds. Nothing in the spectrum tells you so. What gave the mistake away was the deviation.",
    de: "Diese Kopplung läuft über vier Bindungen. Im Spektrum steht das nirgends. Verraten hat den Irrtum die Abweichung.",
  },
  "tour.undo.do": {
    en: "Press Undo at the top left, or press Ctrl or Cmd and Z.",
    de: "Drücke links oben „Rückgängig“ oder Strg bzw. Cmd und Z.",
  },
  "tour.undo.done": {
    en: "{n} ⟨structure|structures⟩ again. The correlation is held back once more and stays in sight.",
    de: "Wieder {n} ⟨Struktur|Strukturen⟩. Die Korrelation ist erneut zurückgehalten und bleibt im Blick.",
  },

  "tour.methyl.title": { en: "A methyl group with too many partners", de: "Eine Methylgruppe mit zu vielen Partnern" },
  "tour.methyl.about": {
    en: "A methyl group has at most four carbons two or three bonds away. The methyl at 0.93 shows more, hence the exclamation mark at 17.83. One of its strong partners must be further off. The weakest of them is 163.11, so the app holds it back.",
    de: "Eine Methylgruppe hat höchstens vier Kohlenstoffe in zwei oder drei Bindungen Abstand. Das Methyl bei 0.93 zeigt mehr, daher das Ausrufezeichen bei 17.83. Einer seiner starken Partner muss weiter weg sein. Der schwächste davon ist 163.11, deshalb hält die App ihn zurück.",
  },
  "tour.methyl.do": {
    en: "See what happens if you take it as usual: click the dashed circle in row 163.11 below “0.93” and press “Use”.",
    de: "Sieh nach, was geschieht, wenn Du ihn wie üblich nimmst: Klicke auf den gestrichelten Kreis in Zeile 163.11 unter „0.93“ und drücke „Verwenden“.",
  },
  "tour.methyl.done": {
    en: "No structure fits. The peak is real, so its usual reading must be wrong.",
    de: "Keine Struktur passt. Das Signal ist echt, also muss die übliche Lesart falsch sein.",
  },

  "tour.four.title": { en: "The best argument", de: "Das beste Argument" },
  "tour.four.about": {
    en: "Deleting the peak would throw away what it says: these two atoms are close. They are only one bond further apart than usual.",
    de: "Das Signal zu löschen hieße wegzuwerfen, was es sagt: Diese beiden Atome liegen nah beieinander. Sie sind nur eine Bindung weiter voneinander entfernt als üblich.",
  },
  "tour.four.do": {
    en: "With the same circle chosen, press “Allow four bonds”.",
    de: "Der Kreis ist noch ausgewählt. Drücke „Vier Bindungen zulassen“.",
  },
  "tour.four.done": {
    en: "1 structure, this time the right one, {mean} ppm off on average. In the other furan this methyl group is five bonds away from 163.11, which is too far. The peak that did not fit decides the case, without any prediction.",
    de: "1 Struktur, diesmal die richtige, im Mittel {mean} ppm daneben. Im anderen Furan liegen zwischen dieser Methylgruppe und 163.11 fünf Bindungen, und das ist zu weit. Das Signal, das nicht passte, entscheidet den Fall, ganz ohne Vorhersage.",
  },

  "tour.doubts.title": { en: "What speaks against it?", de: "Was spricht dagegen?" },
  "tour.doubts.about": {
    en: "“Doubts” lists what speaks against a result and what it cannot say. Below that stands how many structures each way of reading a doubtful correlation would leave.",
    de: "Unter „Zweifel“ steht, was gegen ein Ergebnis spricht und was es nicht sagen kann. Darunter siehst Du, wie viele Strukturen bei jeder Lesart einer zweifelhaften Korrelation blieben.",
  },
  "tour.doubts.do": { en: "Open “Doubts” in the middle.", de: "Öffne in der Mitte „Zweifel“." },
  "tour.doubts.done": {
    en: "For the wrong structure an objection stood at the top. Now cautions and notes are left. Read them as the questions of a careful colleague: each one is something you should be able to answer.",
    de: "Bei der falschen Struktur stand hier ganz oben ein Einwand. Jetzt sind Warnungen und Hinweise übrig. Lies sie wie die Fragen einer sorgfältigen Kollegin: Auf jede solltest Du eine Antwort haben.",
  },

  "tour.end.title": { en: "What you know, and what you do not", de: "Was Du weißt und was nicht" },
  "tour.end.about": {
    en: "Two independent reasons lead to the same constitution: the coupling over four bonds and the predicted shifts. Still open: the configuration, which these spectra do not show, and your own statement about the oxygen. Try taking it back and see what else would fit.",
    de: "Zwei unabhängige Gründe führen zur selben Konstitution: die Kopplung über vier Bindungen und die vorhergesagten Verschiebungen. Offen bleiben die Konfiguration, die diese Spektren nicht zeigen, und Deine eigene Aussage über den Sauerstoff. Nimm sie versuchsweise zurück und sieh, was dann noch passt.",
  },
  "tour.end.do": {
    en: "From now on the line at the top suggests the next step. “Conclude…” on the right puts into writing what you claim and what it rests on. Look around as long as you like; the example cannot be broken. Your own data go in with “Open spectra…”.",
    de: "Ab jetzt schlägt die Zeile ganz oben den nächsten Schritt vor. „Schluss ziehen…“ rechts hält fest, was Du behauptest und worauf es beruht. Sieh Dich um, solange Du magst; das Beispiel kann nicht kaputtgehen. Deine eigenen Daten öffnest Du mit „Spektren öffnen…“.",
  },
});
