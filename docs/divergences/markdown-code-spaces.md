# Markdown: code keeps the spaces at the end of its lines

Spaces at the end of a line can count in code: a line of context in a diff may hold only a space, and a backslash before a space means something else than one at the end of the line. Prettier 3.10.3 removes them from every code block that it does not format itself. rasp keeps the code as it is, in Markdown and in MDX.

With the source, where `·` stands for a space:

````text
```diff
·a
·
-b·
+b
```
````

Prettier prints the following, rasp keeps the source:

````text
```diff
·a

-b
+b
```
````
