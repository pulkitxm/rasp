# Shader headers named `.sh` are left alone

bgfx projects name the shared part of their shaders `.sh`. shfmt 3.15.0 reads this header as a shell script:

```text
uniform vec4 u_params[2];

#define u_time u_params[0].x
```

and removes the semicolon, after which the shader no longer compiles:

```text
uniform vec4 u_params[2]

#define u_time u_params[0].x
```

rasp neither formats nor lints a file without a `#!` line that starts with a C comment, or that has a line starting with `#include <`, `#include "`, `#define`, `#ifdef` or `#ifndef` before any here-document.
