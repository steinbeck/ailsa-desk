# porella-07

`porella-07.json` holds the result of evaluating the spectra by hand: the 13C and 1H positions, the pairs joined by one bond, and every
correlation that was found in the HMBC and the COSY, including those that were left aside. It was made by looking at each crossing of a carbon line and a
proton signal, without automatic peak picking, before the code tested here existed.

The measurement itself is not stored here: nmrXiv sample S3041 (project P232, Miguel Gilabert, National University of Tucumán),
[doi:10.57992/nmrxiv.p232.s3041](https://doi.org/10.57992/nmrxiv.p232.s3041), CC BY 4.0; experiments 2 (13C), 4 (COSY) and 6 (HMBC).
The tests read a folder `porella-07` with these experiments below `$AILSA_DESK_TESTDATA`, or without it the example that comes with the app. That
one holds the raw data, but not the 2D spectra of the vendor, so the comparison with those is left out then.
