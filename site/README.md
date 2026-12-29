# Website

<https://steinbeck.github.io/ailsa-desk/>, built from the documents of this repository. Installation, formats, help and developer
documentation are the same files that are read on GitHub and in the app; only the start page is written here.

| File | Content |
|---|---|
| `build.py` | the generator: which documents, at which address, links between them |
| `home.html`, `frame.html`, `style.css`, `icon.svg` | start page, frame, look |
| `requirements.txt` | the two packages it needs, pinned with checksums |
| `lychee.toml` | which links to other places are checked once a week |

```sh
uv run --no-project --with-requirements site/requirements.txt python site/build.py dist/site
python3 -m http.server --directory dist/site 8000
node ui/dev/site.mjs dist/site <folder>      # axe on every page, light and dark, widths; pictures of the main ones
```

- A new page in `docs/dev/` or `docs/help/` appears by itself. Others are entered at the top of `build.py`.
- `docs/first-structure.md` and its German twin promise that every step is true. After a change of the app `node ui/dev/first-structure.mjs en`
  and `de` follow them to the letter; its pictures come from `ui/dev/pictures.mjs`.
- No scripts, no cookies, nothing from other servers. The policy in `frame.html` enforces it.
- Colours are those of the app (`ui/src/theme.css`). Headings are set in Source Serif 4, which the reports of the app use as well.
- The chart on the start page is a real HMBC, drawn by the app: `ui/dev/pictures.mjs` writes it to `docs/images/chart.svg`.
- The preview other sites show for a link is `docs/images/social.png`, drawn by `ui/dev/social.mjs`. For the repository itself it has to be
  uploaded by hand under Settings → General → Social preview.
