# PHP: an empty file stays empty

mago 1.66.3 writes a line break into an empty PHP file. PHP sends everything outside of `<?php` to the browser, so including such a file starts the page, and a later `header()` or `session_start()` fails with "headers already sent". rasp leaves an empty file as it is.
