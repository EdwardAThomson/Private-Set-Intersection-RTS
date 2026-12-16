# The game state processor for psi-rts (see PLAN.md). Cargo does not see this folder.
#
#   cmake -S chain -B chain/build && cmake --build chain/build -j && chain/build/psirts_tests
#
# The rules and their tests need SQLite, jsoncpp and GoogleTest only. The daemon, when it is written, needs
# libxayagame as well (setup.sh).
cmake_minimum_required (VERSION 3.16)
project (psirts-chain CXX)

set (CMAKE_CXX_STANDARD 17)
set (CMAKE_CXX_STANDARD_REQUIRED ON)
add_compile_options (-Wall -Wextra -Werror)

find_package (PkgConfig REQUIRED)
pkg_check_modules (JSONCPP REQUIRED IMPORTED_TARGET jsoncpp)
pkg_check_modules (SQLITE REQUIRED IMPORTED_TARGET sqlite3)
find_package (GTest REQUIRED)

add_library (psirts_rules STATIC
  base64.cpp
  moves.cpp
  rules.cpp
  schema.cpp
)
target_include_directories (psirts_rules PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries (psirts_rules PUBLIC PkgConfig::JSONCPP PkgConfig::SQLITE)

add_executable (psirts_tests
  tests/base64_tests.cpp
  tests/moves_tests.cpp
  tests/rules_tests.cpp
  tests/schema_tests.cpp
)
target_link_libraries (psirts_tests PRIVATE psirts_rules GTest::gtest GTest::gtest_main)
