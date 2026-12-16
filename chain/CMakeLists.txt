# The game state processor for psi-rts (see PLAN.md). Cargo does not see this folder.
#
#   cmake -S chain -B chain/build && cmake --build chain/build -j && chain/build/psirts_tests
#
# The rules and their tests need SQLite, jsoncpp, GoogleTest and the game's own library, libpsi_rts.a, which
# this builds with Cargo. The daemon, psirtsd, is built too where libxayagame is installed (setup.sh).
cmake_minimum_required (VERSION 3.16)
project (psirts-chain CXX)

set (CMAKE_CXX_STANDARD 17)
set (CMAKE_CXX_STANDARD_REQUIRED ON)
add_compile_options (-Wall -Wextra -Werror)

find_package (PkgConfig REQUIRED)
pkg_check_modules (JSONCPP REQUIRED IMPORTED_TARGET jsoncpp)
pkg_check_modules (SQLITE REQUIRED IMPORTED_TARGET sqlite3)
find_package (GTest REQUIRED)
find_package (Threads REQUIRED)

# The game's library: the audit and the dispute check, from crates/capi. Cargo decides whether it is stale.
set (REPOSITORY ${CMAKE_CURRENT_SOURCE_DIR}/..)
set (PSI_RTS_LIBRARY ${REPOSITORY}/target/release/libpsi_rts.a)
add_custom_target (psi_rts_build
  COMMAND ${CMAKE_COMMAND} -E env --unset=MAKEFLAGS cargo build --release --quiet --package capi
  WORKING_DIRECTORY ${REPOSITORY}
  BYPRODUCTS ${PSI_RTS_LIBRARY}
  COMMENT "libpsi_rts.a (cargo build --release -p capi)"
)
add_library (psi_rts STATIC IMPORTED)
set_target_properties (psi_rts PROPERTIES
  IMPORTED_LOCATION ${PSI_RTS_LIBRARY}
  INTERFACE_INCLUDE_DIRECTORIES ${REPOSITORY}/crates/capi/include
  INTERFACE_LINK_LIBRARIES "Threads::Threads;${CMAKE_DL_LIBS};m"
)
add_dependencies (psi_rts psi_rts_build)

add_library (psirts_rules STATIC
  base64.cpp
  blocks.cpp
  lib_game.cpp
  moves.cpp
  rules.cpp
  schema.cpp
)
target_include_directories (psirts_rules PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries (psirts_rules PUBLIC PkgConfig::JSONCPP PkgConfig::SQLITE psi_rts)

add_executable (psirts_tests
  tests/base64_tests.cpp
  tests/blocks_tests.cpp
  tests/dispute_tests.cpp
  tests/lib_game_tests.cpp
  tests/moves_tests.cpp
  tests/rules_tests.cpp
  tests/schema_tests.cpp
)
target_compile_definitions (psirts_tests PRIVATE PSIRTS_TEST_DATA="${CMAKE_CURRENT_SOURCE_DIR}/tests/data")
target_link_libraries (psirts_tests PRIVATE psirts_rules GTest::gtest GTest::gtest_main)

# The daemon: the rules on the Xaya framework. Left out, and said so, where the framework is not installed.
pkg_check_modules (XAYAGAME IMPORTED_TARGET libxayagame)
find_package (glog QUIET)
find_package (gflags QUIET)
if (XAYAGAME_FOUND AND glog_FOUND AND gflags_FOUND)
  message (STATUS "libxayagame found: building psirtsd")
  add_executable (psirtsd
    logic.cpp
    main.cpp
  )
  target_link_libraries (psirtsd PRIVATE psirts_rules PkgConfig::XAYAGAME glog::glog gflags)
else ()
  message (STATUS "libxayagame not found: psirtsd is not built (chain/setup.sh installs it)")
endif ()
