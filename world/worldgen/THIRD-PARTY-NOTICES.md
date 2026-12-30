# Third-party notices

worldgen is MIT (LICENSE). This file holds the notices of the code in it that is adapted from other projects.

## FastNoiseLite

- Source: https://github.com/Auburn/FastNoiseLite, version 1.1.1, under MIT.
- Used in: `src/opensimplex.rs` (2D OpenSimplex2S only). Modified.

```
MIT License

Copyright(c) 2023 Jordan Peck (jordan.me2@gmail.com)
Copyright(c) 2023 Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
```

## fdlibm, as in FreeBSD's msun

- Source: https://github.com/freebsd/freebsd-src, `lib/msun` (`k_sin.c`, `k_cos.c`, `e_rem_pio2.c`, `s_sin.c`, `s_cos.c`, `s_atan.c`, `e_atan2.c`).
- Used in: `src/organic_rng.rs` (sine, cosine and arctangent that are the same on every machine). Modified.

```
Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

Developed at SunPro, a Sun Microsystems, Inc. business.
Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.
```
