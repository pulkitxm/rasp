# HTML: pages of October CMS and Winter CMS stay as written

A page, layout, partial or mail template of these systems is a `.htm` file with settings in the INI format, then PHP code and then the markup, with a line of `==` between the parts. Prettier 3.10.3 reads the settings as text and joins their lines, so the page loses its address and its layout. rasp leaves an HTML file as it is when it does not start with `<` and has a line with only `==`.

With the source:

```html
title = "Blog post"
url = "/blog/:slug"
==
<h1>{{ post.title }}</h1>
```

Prettier prints the following, and rasp prints the source:

```html
title = "Blog post" url = "/blog/:slug" ==
<h1>{{ post.title }}</h1>
```
