#include "moves.hpp"

#include <gtest/gtest.h>

#include <sstream>

namespace psirts
{
namespace
{

Json::Value
J (const std::string& text)
{
  Json::Value v;
  std::istringstream in (text);
  in >> v;
  return v;
}

/** Base64 of `n` bytes.  */
std::string
Blob (const size_t n)
{
  Bytes bytes;
  for (size_t i = 0; i < n; ++i)
    bytes.push_back (static_cast<uint8_t> (i * 7 + 3));
  return EncodeBase64 (bytes);
}

std::string
Q (const std::string& s)
{
  return "\"" + s + "\"";
}

const std::string HELLO = Q (Blob (HELLO_BYTES));

template <typename T>
  T
  Parsed (const std::string& text)
{
  const auto mv = ParseMove (J (text));
  EXPECT_TRUE (mv.has_value ()) << text;
  EXPECT_TRUE (std::holds_alternative<T> (*mv)) << text;
  return std::get<T> (*mv);
}

void
ExpectRefused (const std::string& text)
{
  EXPECT_FALSE (ParseMove (J (text)).has_value ()) << text;
}

TEST (MovesTests, Host)
{
  const auto mv = Parsed<HostMove> ("{\"h\": {\"g\": " + HELLO + ", \"s\": 25}}");
  EXPECT_EQ (mv.greeting.size (), HELLO_BYTES);
  EXPECT_EQ (mv.greeting[1], 10);
  EXPECT_EQ (mv.stake, 25);
  EXPECT_EQ (Parsed<HostMove> ("{\"h\": {\"g\": " + HELLO + ", \"s\": 0}}").stake, 0);
  EXPECT_EQ (Parsed<HostMove> ("{\"h\": {\"g\": " + HELLO + ", \"s\": 1000000}}").stake, MAX_STAKE);

  ExpectRefused ("{\"h\": {\"g\": " + HELLO + "}}");
  ExpectRefused ("{\"h\": {\"s\": 25}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": 25, \"m\": 1}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": -1}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": 1000001}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": 2.5}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": 25.0}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": \"25\"}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": true}}");
  ExpectRefused ("{\"h\": {\"g\": " + HELLO + ", \"s\": null}}");
  /* A greeting a byte short or long, empty, or not a string.  */
  ExpectRefused ("{\"h\": {\"g\": " + Q (Blob (HELLO_BYTES - 1)) + ", \"s\": 25}}");
  ExpectRefused ("{\"h\": {\"g\": " + Q (Blob (HELLO_BYTES + 1)) + ", \"s\": 25}}");
  ExpectRefused ("{\"h\": {\"g\": \"\", \"s\": 25}}");
  ExpectRefused ("{\"h\": {\"g\": 5, \"s\": 25}}");
  ExpectRefused ("{\"h\": {\"g\": [" + HELLO + "], \"s\": 25}}");
  /* Base64 with a space in it.  */
  ExpectRefused ("{\"h\": {\"g\": " + Q (" " + Blob (HELLO_BYTES).substr (1)) + ", \"s\": 25}}");
  ExpectRefused ("{\"h\": []}");
  ExpectRefused ("{\"h\": 1}");
}

TEST (MovesTests, Join)
{
  const auto mv = Parsed<JoinMove> ("{\"j\": {\"m\": 7, \"g\": " + HELLO + ", \"s\": 10}}");
  EXPECT_EQ (mv.match, 7);
  EXPECT_EQ (mv.greeting.size (), HELLO_BYTES);
  EXPECT_EQ (mv.stake, 10);

  ExpectRefused ("{\"j\": {\"g\": " + HELLO + ", \"s\": 10}}");
  ExpectRefused ("{\"j\": {\"m\": 0, \"g\": " + HELLO + ", \"s\": 10}}");
  ExpectRefused ("{\"j\": {\"m\": -7, \"g\": " + HELLO + ", \"s\": 10}}");
  ExpectRefused ("{\"j\": {\"m\": \"7\", \"g\": " + HELLO + ", \"s\": 10}}");
  ExpectRefused ("{\"j\": {\"m\": 7.0, \"g\": " + HELLO + ", \"s\": 10}}");
  ExpectRefused ("{\"j\": {\"m\": 7, \"g\": " + HELLO + ", \"s\": 10, \"x\": 1}}");
  ExpectRefused ("{\"j\": {\"m\": 7, \"g\": " + Q (Blob (64)) + ", \"s\": 10}}");
  /* A match number past what a signed 64-bit number holds.  */
  ExpectRefused ("{\"j\": {\"m\": 9223372036854775808, \"g\": " + HELLO + ", \"s\": 10}}");
}

TEST (MovesTests, Result)
{
  const auto mv = Parsed<ResultMove> (R"({"r": {"m": 7, "t": 1135, "l": [0, 1]}})");
  EXPECT_EQ (mv.match, 7);
  EXPECT_EQ (mv.turns, 1135u);
  EXPECT_FALSE (mv.lost[0]);
  EXPECT_TRUE (mv.lost[1]);
  Parsed<ResultMove> (R"({"r": {"m": 7, "t": 0, "l": [0, 0]}})");
  Parsed<ResultMove> (R"({"r": {"m": 7, "t": 4294967295, "l": [1, 1]}})");

  ExpectRefused (R"({"r": {"m": 7, "t": 4294967296, "l": [0, 1]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": -1, "l": [0, 1]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": [0]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": [0, 1, 0]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": [0, 2]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": [false, true]}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": {"0": 0, "1": 1}}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10}})");
  ExpectRefused (R"({"r": {"m": 7, "t": 10, "l": [0, 1], "w": 0}})");
}

TEST (MovesTests, Dispute)
{
  EXPECT_EQ (Parsed<DisputeMove> (R"({"d": {"m": 3}})").match, 3);
  ExpectRefused (R"({"d": {}})");
  ExpectRefused (R"({"d": {"m": 3, "x": "Zg=="}})");
  ExpectRefused (R"({"d": {"m": 0}})");
  ExpectRefused (R"({"d": 3})");
}

TEST (MovesTests, Show)
{
  const auto mv = Parsed<ShowMove> ("{\"s\": {\"m\": 3, \"x\": " + Q (Blob (6000)) + "}}");
  EXPECT_EQ (mv.match, 3);
  EXPECT_EQ (mv.shown.size (), 6000u);
  EXPECT_EQ (Parsed<ShowMove> ("{\"s\": {\"m\": 3, \"x\": " + Q (Blob (MAX_SHOWN_BYTES)) + "}}").shown.size (),
             MAX_SHOWN_BYTES);

  ExpectRefused ("{\"s\": {\"m\": 3, \"x\": " + Q (Blob (MAX_SHOWN_BYTES + 1)) + "}}");
  ExpectRefused (R"({"s": {"m": 3, "x": ""}})");
  ExpectRefused (R"({"s": {"m": 3}})");
  ExpectRefused (R"({"s": {"m": 3, "x": "Zh=="}})");
  ExpectRefused (R"({"s": {"x": "Zg=="}})");
}

TEST (MovesTests, Claim)
{
  EXPECT_EQ (Parsed<ClaimMove> ("{\"c\": {\"m\": 3, \"x\": " + Q (Blob (CLAIM_BYTES)) + "}}").claims.size (),
             CLAIM_BYTES);
  const auto many = Parsed<ClaimMove> ("{\"c\": {\"m\": 3, \"x\": "
                                       + Q (Blob (CLAIM_BYTES * MAX_CLAIMS_PER_MOVE)) + "}}");
  EXPECT_EQ (many.claims.size (), CLAIM_BYTES * MAX_CLAIMS_PER_MOVE);

  /* Not a whole number of claims, none, or too many.  */
  ExpectRefused ("{\"c\": {\"m\": 3, \"x\": " + Q (Blob (CLAIM_BYTES - 1)) + "}}");
  ExpectRefused ("{\"c\": {\"m\": 3, \"x\": " + Q (Blob (CLAIM_BYTES + 1)) + "}}");
  ExpectRefused (R"({"c": {"m": 3, "x": ""}})");
  ExpectRefused ("{\"c\": {\"m\": 3, \"x\": " + Q (Blob (CLAIM_BYTES * (MAX_CLAIMS_PER_MOVE + 1))) + "}}");
}

TEST (MovesTests, OneMoveAndOnlyOne)
{
  ExpectRefused ("{}");
  ExpectRefused ("[]");
  ExpectRefused ("null");
  ExpectRefused ("\"h\"");
  ExpectRefused ("7");
  ExpectRefused (R"({"z": {"m": 3}})");
  ExpectRefused (R"({"D": {"m": 3}})");
  ExpectRefused (R"({"d": {"m": 3}, "r": {"m": 3, "t": 1, "l": [0, 1]}})");
  ExpectRefused (R"([{"d": {"m": 3}}])");
}

} // anonymous namespace
} // namespace psirts
