#!/bin/bash
# Builds what the game state processor needs, on Ubuntu 24.04 (GCC 13, CMake 3.28): libxayagame, the Xaya X
# bridge to an EVM chain, and Foundry's local chain (anvil). Every part is pinned. About ten minutes on four
# cores. Run as root, or with sudo for the install steps. Sources go in $XAYA_SRC (default ~/xaya-src).
#
# The pins and the order are those of the author's xaya-roguelike (devnet/deploy/Dockerfile), which is the
# stack this was tried against. One difference: the Solidity compilers are fetched from their GitHub releases
# and the contracts are built offline, so that a machine that may not reach binaries.soliditylang.org can
# still build them.
set -ex
export DEBIAN_FRONTEND=noninteractive
SRC="${XAYA_SRC:-$HOME/xaya-src}"
JOBS="$(nproc)"
mkdir -p "$SRC" && cd "$SRC"

apt-get update -q
apt-get install -y -q --no-install-recommends \
  build-essential cmake git ca-certificates curl autoconf automake libtool autoconf-archive pkg-config \
  libjsoncpp-dev libgoogle-glog-dev libgflags-dev libprotobuf-dev protobuf-compiler python3-protobuf \
  libsqlite3-dev liblmdb-dev libzmq3-dev libcurl4-openssl-dev libmicrohttpd-dev libsecp256k1-dev libssl-dev \
  zlib1g-dev libboost-all-dev libunivalue-dev libwebsocketpp-dev libmariadb-dev libargtable2-dev \
  python3 python3-venv python3-dev python3-pip

# The distribution's packages of these three are too old for libxayagame.
[ -d gtest ] || git clone -q https://github.com/google/googletest.git --branch v1.14.0 --depth 1 gtest
cmake -S gtest -B gtest/build -DCMAKE_INSTALL_PREFIX=/usr/local
cmake --build gtest/build -j"$JOBS" && cmake --install gtest/build && ldconfig

[ -d cppzmq ] || git clone -q https://github.com/zeromq/cppzmq.git --branch v4.10.0 --depth 1 cppzmq
cmake -S cppzmq -B cppzmq/build -DCPPZMQ_BUILD_TESTS=OFF -DCMAKE_INSTALL_PREFIX=/usr/local
cmake --build cppzmq/build -j"$JOBS" && cmake --install cppzmq/build && ldconfig

[ -d jsonrpc ] || git clone -q https://github.com/cinemast/libjson-rpc-cpp.git --branch v1.4.1 --depth 1 jsonrpc
cmake -S jsonrpc -B jsonrpc/build -DCOMPILE_TESTS=OFF -DCOMPILE_STUBGEN=ON -DCOMPILE_EXAMPLES=OFF \
  -DREDIS_SERVER=NO -DREDIS_CLIENT=NO -DCMAKE_INSTALL_PREFIX=/usr/local
cmake --build jsonrpc/build -j"$JOBS" && cmake --install jsonrpc/build && ldconfig

[ -d ethutils ] || git clone -q https://github.com/xaya/eth-utils.git ethutils
(cd ethutils && git checkout -q ece89a90a62f406deeb8dc25534b94fc091438f4 \
  && ./autogen.sh && ./configure --prefix=/usr/local && make -j"$JOBS" && make install) && ldconfig

[ -d mypp ] || git clone -q https://github.com/xaya/mypp.git mypp
(cd mypp && git checkout -q c3895a6b157d1cb68e9d9c6835ec11b01278312c \
  && ./autogen.sh && ./configure --prefix=/usr/local && make -j"$JOBS" && make install) && ldconfig

[ -d libxayagame ] || git clone -q https://github.com/xaya/libxayagame.git libxayagame
(cd libxayagame && git checkout -q 81249f1f93342f4005993ac3b64341a3cca8d7ae \
  && cmake -B build -DCMAKE_INSTALL_PREFIX=/usr/local && cmake --build build -j"$JOBS" \
  && cmake --install build) && ldconfig
pkg-config --modversion libxayagame

curl -sfL "https://github.com/foundry-rs/foundry/releases/download/nightly-1186156961f648273299ac067d098ee0e33a0d7e/foundry_nightly_linux_amd64.tar.gz" \
  | tar zx -C /usr/local/bin
anvil --version

# The two compilers the bridge's contracts ask for, where Foundry looks for them.
for version in 0.7.6 0.8.26; do
  at="$HOME/.local/share/svm/$version"
  mkdir -p "$at"
  [ -x "$at/solc-$version" ] || curl -sfL -o "$at/solc-$version" \
    "https://github.com/ethereum/solidity/releases/download/v$version/solc-static-linux"
  chmod +x "$at/solc-$version"
done

[ -d xayax ] || git clone -q https://github.com/xaya/xayax.git xayax
cd xayax
git checkout -q 0e07223556664f66bbf401e646a99020b6821d3e
git submodule update -q --init --recursive
python3 -m venv .venv
.venv/bin/pip install -q --upgrade pip
.venv/bin/pip install -q web3==7
./autogen.sh && ./configure
(cd eth/solidity && forge build --offline)
sed -i 's/^\tforge build$/\tforge build --offline/' eth/solidity/Makefile
(cd eth && ../.venv/bin/python3 gen-contract-constants.py > contract-constants.cpp)
make -j"$JOBS" && make install && ldconfig
.venv/bin/pip install -q -e .
which xayax-eth
echo "done: python for the devnet scripts is $SRC/xayax/.venv/bin/python3"
