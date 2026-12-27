Rust software rasterizer inspired by Sebastian Lague https://www.youtube.com/watch?v=yyJ-hdISgnw

Currently can load .obj files with textures and apply simple shading using normal maps 

![a399e4](https://github.com/user-attachments/assets/8fbbb5c2-5925-4d5b-9d81-f96dfedc2175)

Controls:
* WASD for forward/backward + right/left
* SHIFT to go down vertically
* SPACE to go up vertically
* CLICK to pan with mouse
* SCROLL with mouse to zoom in and out

## Benchmarking

Render a fixed camera path with no input and write the timings to `bench.csv`:

```bash
RUSTERIZER_BENCH_FRAMES=2000 cargo run --release
```

Compare the speed of two commits:

```bash
bench/ab.sh main HEAD
```

See [bench/README.md](bench/README.md) for what is measured and how to read the results.

TODO:
* [x] Modularize code 
* [x] Multithreading
* [ ] Find way to multithread unsafe writing to shared buffer
* [ ] Min-max performance (SIMD)?
* [ ] Geometry culling?
* [ ] Adapting to write a GPU shader
* [ ] Raytracing
* [ ] Loading/transformming multiple models and arranging scenes
* [x] User interactable camera
