# Work report: rasp audit web against Lighthouse (AUD5)

In progress. Base: settings-with-review.

Done so far:
- 47 static sites and example apps collected from npm and PyPI packages, built and served locally.
- A runner that measures each page three times with plain Lighthouse 13.9.1 and with rasp, on the phone and the desktop setting, with the same Chrome.
- Found: rasp pins Lighthouse 13.9.0, the newest is 13.9.1; the saved result of a page does not notice a new browser behind a wrapper script.
