// Fills an open project with the example solved by hand (nmrXiv S3041, C14H18O2, CC-BY-4.0): atoms, chain, methyl links.
// Runs inside the page, through the same requests the interface sends.
export async function fillExample(page) {
  await page.evaluate(async () => {
    const { run } = await import("/src/core/client.ts");
    const carbons = [
      [199.95, 0, "sp2", []],
      [163.11, 0, "sp2", []],
      [142.8, 1, "sp2", [7.31]],
      [117.32, 0, "sp2", []],
      [107.2, 1, "sp2", [6.64]],
      [57.93, 0, "sp3", []],
      [47.54, 0, "sp3", []],
      [38.13, 1, "sp3", [1.83]],
      [30.73, 2, "sp3", [2.66, 1.45]],
      [29.43, 2, "sp3", [2.85, 2.66]],
      [28.54, 2, "sp3", [1.76, 1.21]],
      [19.7, 3, "sp3", [1.08]],
      [17.83, 3, "sp3", [0.93]],
      [14.57, 3, "sp3", [0.86]],
    ];
    await run("sample.set", { formula: "C14H18O2", solvent: "CDCl3" });
    const a = [];
    for (const [shift, h, hybrid, protons] of carbons) {
      const r = await run(
        "atoms.add",
        { element: "C", shift, hydrogens: [h], hybrid: [hybrid], proton_shifts: protons },
        "DEPT-135 and HSQC",
      );
      a.push(r.created[0]);
    }
    await run("atoms.add", { element: "O", hydrogens: [0], hybrid: ["sp2"], proton_shifts: [] });
    await run("atoms.add", { element: "O", hydrogens: [0, 1], hybrid: ["sp2", "sp3"], proton_shifts: [] });
    const link = (kind, pairs, status = "used", reach) =>
      pairs.reduce(
        (p, [x, y]) => p.then(() => run("links.add", { kind, a: [a[x - 1]], b: [a[y - 1]], status, reach })),
        Promise.resolve(),
      );
    await link("cosy", [
      [3, 5],
      [9, 11],
      [11, 8],
      [8, 14],
    ]);
    await link("hmbc", [
      [1, 12],
      [6, 12],
      [7, 12],
      [9, 12],
      [6, 13],
      [7, 13],
      [8, 13],
      [10, 13],
      [7, 14],
      [8, 14],
      [11, 14],
    ]);
    await link("hmbc", [
      [2, 3],
      [4, 3],
      [5, 3],
      [2, 5],
      [4, 5],
      [3, 5],
      [1, 9],
      [6, 9],
      [2, 10],
      [4, 10],
      [6, 10],
      [7, 10],
      [8, 10],
    ]);
    await link("hmbc", [[2, 13]], "held");
    await link("hmbc", [[5, 10]], "held");
    await link("hmbc", [[1, 5]], "used", [2, 4]);
    await link("hmbc", [[12, 14]], "rejected");
  });
}
