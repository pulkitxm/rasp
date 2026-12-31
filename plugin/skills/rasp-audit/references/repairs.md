# Common repairs

## Performance

| Finding                          | Repair                                                                                                                                                                                     |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Largest Contentful Paint is late | Find the element in the report. An image: serve it at the size it is shown, as AVIF or WebP, with `fetchpriority="high"` and without `loading="lazy"`. Text: see render blocking and fonts |
| `render-blocking-script`         | `defer` or `type="module"`, or move it to the end of the body when it must run in order                                                                                                    |
| `render-blocking-css`            | Remove unused rules, split styles by page, inline the few that the first screen needs                                                                                                      |
| `large-asset`                    | Compress it, make it smaller, or load it when it is needed. Limits are 250 KB for an image, 300 KB for a script, 100 KB for styles and 150 KB for a font                                   |
| Total Blocking Time is high      | Ship less script: load widgets on first use, drop large libraries, split long tasks                                                                                                        |
| Unused script or styles          | Import only what the page uses. Look for a library that is pulled in whole                                                                                                                 |
| Fonts                            | `font-display: swap`, a WOFF2 subset, `preload` for the one that the first screen uses                                                                                                     |
| Layout shift, `image-dimensions` | `width` and `height` on each image and video, room for content that comes later                                                                                                            |
| Compression or cache headers     | A setting of the server or host. A local run cannot show it: tell the user                                                                                                                 |

## Accessibility

| Finding                                  | Repair                                                                |
| ---------------------------------------- | --------------------------------------------------------------------- |
| `image-alt`                              | Say what the image shows. `alt=""` only when it is decoration         |
| Color contrast                           | Change the color in the design token, not in one element              |
| Buttons, links and fields without a name | Visible text, a `<label>`, or `aria-label` when there is only an icon |
| Headings out of order                    | Use the level that fits the outline and style it with CSS             |
| `viewport-zoom`                          | Remove `user-scalable=no` and `maximum-scale`                         |
| `html-lang`                              | `lang` on `<html>` in the layout                                      |

A score of 100 does not prove that a site is accessible. Use the page with the keyboard too.

## SEO

| Finding                       | Repair                                                                             |
| ----------------------------- | ---------------------------------------------------------------------------------- |
| `document-title`, description | One of its own for each page, written from its content                             |
| `sitemap-missing-page`        | The sitemap lists a page the build does not make. Repair the link or the generator |
| `sitemap-unlisted-page`       | Add the page to the sitemap, or mark it `noindex` when it should not be found      |
| Links with no meaning         | Say where the link goes instead of "click here"                                    |

## Scores that change between runs

Use `--runs 5`, close other programs and use `--jobs 1`. rasp measures a page that misses a budget a second time by itself. Compare a baseline only on the same kind of machine.

## A baseline

```sh
rasp audit web dist --update-baseline
```

This writes `.rasp/audit/baseline.json`. Commit it. Later runs exit `1` when a score or a size gets worse. Update it only after a change that the user accepts, never to silence a regression.

## A live site or a preview

```sh
rasp audit web https://example.com --sitemap
```

Without `--sitemap` only that one address is measured. Audit only sites that the user owns.
