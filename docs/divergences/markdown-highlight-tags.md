# Markdown: code between highlight tags stays as written

Jekyll shows the text between `{% highlight ruby %}` and `{% endhighlight %}` as code, and Hugo does the same with `{{< highlight go >}}`. Prettier 3.10.3 reads the lines between the tags as text: it removes their indentation and joins some of them. rasp keeps everything between the tags `highlight`, `codeblock`, `code` and `mermaid` and formats the text around them.

With the source:

```text
{% highlight python %}
def run():
    if ready:
        # start here
        start()
{% endhighlight %}
```

Prettier prints the following, which does not run as Python any more:

```text
{% highlight python %}
def run():
if ready: # start here
start()
{% endhighlight %}
```

rasp keeps the source.
