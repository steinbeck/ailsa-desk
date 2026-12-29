# Your first structure in ten minutes

You start with six spectra of a real natural product and end with a structure, the reasons for it and a report. The spectra come with
the app. You need no data of your own and no account, and nothing leaves your computer.

Words in **bold** stand on the screen exactly like this. If your system is set to German, the app speaks German:
[Deine erste Struktur in zehn Minuten](first-structure.de.md).

## 1. Install and start

Take the file for your system from the [releases page](https://github.com/steinbeck/ailsa-desk/releases) and open it as described under
[Installing](install.md). macOS and Windows will warn, because the packages are not signed yet; that page says how to check the file first.

- **You see:** a window that asks **Which structure fits your spectra?**
- **If not:** the very first start on a Mac can take some seconds. If the system blocks the app, go back to [Installing](install.md).

## 2. Open the example

Press **Try the example**. A tour appears below the top bar. It explains more than this page and takes the same way; if you prefer it,
follow it and read here only what you miss. To go on with this page, press the cross at its right end (**Leave the tour**).

- **You see:** six buttons above the spectrum, **1H**, **13C**, **DEPT-135**, **COSY**, **HSQC** and **HMBC**. The line at the very top asks
  **What is the molecular formula?** From now on this line always holds the next step.
- **If not:** if the start screen offers **From the beginning** in place of **Try the example**, you have been here before. Press that.

## 3. Enter the formula

Click the field at the top left, type `C14H18O2` and press Enter.

- **You see:** **6 double bond equivalents** at the bottom left. Rings and double bonds together have to make six.
- **If not:** if the number differs, look for a typing error, such as a zero in place of the letter O.

## 4. Say which lines are signals

Press **Pick above 8 × noise** in the line at the top. The 13C spectrum gets a shift above each line. The solvent at 77 ppm is recognised
and struck through.

Now the app counts 15 signals for 14 carbons. One is too many. Press **Look at them**: the spectrum shows the weakest one, at 29.71 ppm. It is
hardly more than a bump beside its neighbours. In CDCl₃ this is where grease from glassware shows up. Press **29.71 is impurity**.

![The 13C spectrum between 27 and 34 ppm: three tall lines and, marked in red, a tiny one at 29.7 ppm. The line at the top asks which signals do not belong to the substance.](images/first-signals-light.webp)

- **You see:** **14 signals for 14 carbons. What kind of carbon is each?**
- **If not:** the arrow at the top left takes back one step at a time (Ctrl+Z, on the Mac ⌘Z).

With your own data, look twice here. Carbons without hydrogen are weak as well, and one that is called an impurity by mistake takes the
right structure with it.

## 5. Let the app propose atoms and correlations

Press the button in the line at the top three times, and look at what changes each time:

| Press | What happens |
|---|---|
| **Propose atoms** | 16 atoms on the left, named by their shifts, with their hydrogens. A dashed frame means: left open. |
| **Propose correlations from COSY** | which protons are neighbours |
| **Propose correlations from HMBC** | which carbons lie two or three bonds from a proton; circles appear around the cross-peaks |

After each press the search on the right runs again. Between COSY and HMBC it finds hundreds of structures and stops at a limit. Those
drawn there mean nothing yet; the HMBC is still missing.

![The HMBC spectrum with circles around its cross-peaks; atoms on the left; on the right seven structures, the first one drawn.](images/spectra-light.webp)

- **You see:** **7 structures** on the right, the first with **1.9 ppm on average**. That is how far the predicted 13C shifts lie from the
  measured ones. Solid circles are correlations in use; dashed ones are held back, because they are weak or doubtful.
- **If not:** wait until **Searching…** is gone. If the number stays different, a step before was another one: compare the list under
  **Record** at the bottom right, and take steps back until both agree.

## 6. Add what you know

The search knows no shifts. That 199.95 ppm is a ketone is obvious to you and unknown to it. The line at the top asks **Is 199.95 ppm a C=O?**
Press **Yes, bond it to O1**.

- **You see:** **6 structures**. These are all that fit your entries, not a selection.
- **If not:** at **No structure fits** an entry is wrong or too strict. Take back the last step.

## 7. Compare

Press **Compare them** in the line at the top.

- **You see:** candidate 1 and candidate 2 side by side, with **1.9 ppm** and **7.0 ppm mean deviation**. Coloured circles mark the carbons whose
  shift does not fit; candidate 2 has five of them, one off by 24 ppm.
- **If not:** if there are structures but no deviations, the part that predicts shifts is not running. Close the app and start it again; if that
  does not help, see [When something does not work](help/en/trouble.md).

## 8. Doubt it

A good number is no proof. Open **Doubts** in the middle and press **Search with long-range couplings**. The app then assumes that one or two
of the HMBC signals come from couplings over four bonds, whichever they are, and searches again.

- **You see:** under **If couplings reach further** a small table: 6, 8 and 35 structures, and each time **The same.** first candidate. So the result
  does not hang on that assumption.
- **If not:** the table takes a few seconds to fill. The cautions above it are normal. Read them as the questions of a careful colleague.

## 9. Conclude

Press **Conclude…** at the top right. The window **What can be said?** opens with **This structure fits best** chosen, and with what the
conclusion rests on and what is still open. Read both lists, then press **Record conclusion**.

![The window for the conclusion: four possible statements, the structure, a list of what it rests on and a list of what is still open.](images/first-conclusion-light.webp)

- **You see:** **Your conclusion** with **Candidate 1** on the right. **Withdraw** takes it back.
- **If not:** **Conclude…** is there only after a search has ended.

## 10. Take the report with you

Open **Report** in the middle.

![The report: the structure with the one carbon that is off, formula, deviation, rank and search beside it, below what the conclusion rests on.](images/first-report-light.webp)

- **You see:** **Proposed structure**, the drawing, the deviation, and below it **What it rests on** and **What is open**. Click a statement to see
  the measurement behind it.
- **Report as PDF…** saves it, **Text for a journal…** writes the data as journals want them, **Save…** offers structures and data in
  other formats.
- **Save as…** in the top bar keeps the whole project, spectra included, in one file.

## What you have now, and what not

You have the constitution of the compound: which atom is bonded to which. It agrees with the published one. You do not have its
configuration; these spectra do not show it, and the report says so. Two things came from you and not from a measurement: that the line at
29.71 ppm is an impurity, and that 199.95 ppm is a ketone. Both stand in the record and can be taken back at any time.

## Go on

- **Your own data:** drag the folder from the spectrometer onto the window. [Which files can be read](file-formats.md), and
  [getting started](help/en/start.md) with what you need.
- **Understand more:** the tour goes deeper. It shows how a single wrong correlation leads to a convincing wrong structure.
- **Something was different from this page?** Please [tell us](https://github.com/steinbeck/ailsa-desk/issues). A page like this one is only
  good if every step is true.
