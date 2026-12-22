# HTML: the ends of a conditional comment stay in one piece

Outlook and old versions of Internet Explorer read the text between `<!--[if gte mso 9]>` and `<![endif]-->`. When no space stands next to these marks, Prettier 3.10.3 breaks the lines inside them, so `<!` and `[endif]-->` land on two lines and Outlook does not find the end. rasp breaks the line on the inner side of the mark. Browsers read the whole text as a comment, so nothing changes for them.

With the source:

```text
<!--[if gte mso 9]><style>li { text-indent: -1em; }</style><![endif]-->
```

Prettier prints:

```text
<!--[if gte mso 9
  ]><style>
    li {
      text-indent: -1em;
    }
  </style><!
[endif]-->
```

rasp prints:

```text
<!--[if gte mso 9]>
  <style>
    li {
      text-indent: -1em;
    }
  </style>
<![endif]-->
```
