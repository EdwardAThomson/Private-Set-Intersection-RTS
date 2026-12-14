# Test vectors from the C++ library

`crates/psi/tests/vectors/cpp.txt` is written by `gen_vectors.cpp`, built against the C++ PSI library
(`EdwardAThomson/Private-Set-Intersection`). The Rust tests (`crates/psi/tests/vectors.rs`) check that the port
gives the same bytes, and that the sealed packets' cipher is libsodium's secretbox. The file in the repository came from that library at commit `852ea63`, with libsodium 1.0.18.

To write it again (needs `g++` and libsodium's headers, `libsodium-dev` on Debian and Ubuntu):

```bash
git clone https://github.com/EdwardAThomson/Private-Set-Intersection /tmp/psi-cpp
P=/tmp/psi-cpp
gcc -O2 -c -DBLAKE3_NO_SSE2 -DBLAKE3_NO_SSE41 -DBLAKE3_NO_AVX2 -DBLAKE3_NO_AVX512 \
    $P/third_party/blake3/blake3.c $P/third_party/blake3/blake3_dispatch.c $P/third_party/blake3/blake3_portable.c
g++ -std=c++17 -O2 -I$P/src -I$P/third_party/blake3 tools/vectors/gen_vectors.cpp \
    $P/src/psi_protocol.cpp $P/src/derivation.cpp $P/src/position_utils.cpp $P/src/random_utils.cpp \
    $P/src/crypto_utils.cpp $P/src/secretbox_utils.cpp $P/src/blake3_utils.cpp $P/src/serialization_utils.cpp \
    blake3.o blake3_dispatch.o blake3_portable.o -lsodium -lpthread -o /tmp/gen_vectors
/tmp/gen_vectors > crates/psi/tests/vectors/cpp.txt
```

Nothing in it is random: every secret comes from the fixed master keys in the generator, so a second run writes
the same file. A change to the file means the C++ library's bytes changed, and the Rust port must follow.
