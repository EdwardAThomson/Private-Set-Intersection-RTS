#include "moves.hpp"

#include <limits>
#include <string>

namespace psirts
{

namespace
{

/** Whether `obj` is an object with exactly the members named.  */
bool
HasExactly (const Json::Value& obj, std::initializer_list<const char*> names)
{
  if (!obj.isObject () || obj.size () != names.size ())
    return false;
  for (const char* name : names)
    if (!obj.isMember (name))
      return false;
  return true;
}

/**
 * A whole number from `low` to `high`.  A number written with a fraction or an exponent is refused even if
 * its value is whole (1.0, 1e3): one value, one way of writing it.
 */
std::optional<int64_t>
WholeNumber (const Json::Value& v, const int64_t low, const int64_t high)
{
  if (!v.isInt64 () || v.type () == Json::realValue)
    return std::nullopt;
  const int64_t n = v.asInt64 ();
  if (n < low || n > high)
    return std::nullopt;
  return n;
}

std::optional<int64_t>
MatchNumber (const Json::Value& v)
{
  return WholeNumber (v, 1, std::numeric_limits<int64_t>::max ());
}

/** Bytes from a base64 string of at most `most` bytes, and at least one.  */
std::optional<Bytes>
BytesOf (const Json::Value& v, const size_t most)
{
  if (!v.isString ())
    return std::nullopt;
  const std::string text = v.asString ();
  /* Turn away an over-long string before any work is done on it.  */
  if (text.empty () || text.size () > (most + 2) / 3 * 4)
    return std::nullopt;
  auto bytes = DecodeBase64 (text);
  if (!bytes || bytes->empty () || bytes->size () > most)
    return std::nullopt;
  return bytes;
}

std::optional<Move>
ParseHost (const Json::Value& body)
{
  if (!HasExactly (body, {"g", "s"}))
    return std::nullopt;
  auto greeting = BytesOf (body["g"], HELLO_BYTES);
  const auto stake = WholeNumber (body["s"], 0, MAX_STAKE);
  if (!greeting || greeting->size () != HELLO_BYTES || !stake)
    return std::nullopt;
  return HostMove{std::move (*greeting), *stake};
}

std::optional<Move>
ParseJoin (const Json::Value& body)
{
  if (!HasExactly (body, {"m", "g", "s"}))
    return std::nullopt;
  const auto match = MatchNumber (body["m"]);
  auto greeting = BytesOf (body["g"], HELLO_BYTES);
  const auto stake = WholeNumber (body["s"], 0, MAX_STAKE);
  if (!match || !greeting || greeting->size () != HELLO_BYTES || !stake)
    return std::nullopt;
  return JoinMove{*match, std::move (*greeting), *stake};
}

std::optional<Move>
ParseResult (const Json::Value& body)
{
  if (!HasExactly (body, {"m", "t", "l"}))
    return std::nullopt;
  const auto match = MatchNumber (body["m"]);
  const auto turns = WholeNumber (body["t"], 0, std::numeric_limits<uint32_t>::max ());
  const Json::Value& l = body["l"];
  if (!match || !turns || !l.isArray () || l.size () != 2)
    return std::nullopt;
  std::array<bool, 2> lost;
  for (Json::ArrayIndex i = 0; i < 2; ++i)
    {
      const auto flag = WholeNumber (l[i], 0, 1);
      if (!flag)
        return std::nullopt;
      lost[i] = (*flag == 1);
    }
  return ResultMove{*match, static_cast<uint32_t> (*turns), lost};
}

std::optional<Move>
ParseDispute (const Json::Value& body)
{
  if (!HasExactly (body, {"m"}))
    return std::nullopt;
  const auto match = MatchNumber (body["m"]);
  if (!match)
    return std::nullopt;
  return DisputeMove{*match};
}

std::optional<Move>
ParseShow (const Json::Value& body)
{
  if (!HasExactly (body, {"m", "x"}))
    return std::nullopt;
  const auto match = MatchNumber (body["m"]);
  auto shown = BytesOf (body["x"], MAX_SHOWN_BYTES);
  if (!match || !shown)
    return std::nullopt;
  return ShowMove{*match, std::move (*shown)};
}

std::optional<Move>
ParseClaim (const Json::Value& body)
{
  if (!HasExactly (body, {"m", "x"}))
    return std::nullopt;
  const auto match = MatchNumber (body["m"]);
  auto claims = BytesOf (body["x"], CLAIM_BYTES * MAX_CLAIMS_PER_MOVE);
  if (!match || !claims || claims->size () % CLAIM_BYTES != 0)
    return std::nullopt;
  return ClaimMove{*match, std::move (*claims)};
}

} // anonymous namespace

std::optional<Move>
ParseMove (const Json::Value& mv)
{
  if (!mv.isObject () || mv.size () != 1)
    return std::nullopt;
  const std::string kind = mv.getMemberNames ()[0];
  const Json::Value& body = mv[kind];
  if (kind == "h")
    return ParseHost (body);
  if (kind == "j")
    return ParseJoin (body);
  if (kind == "r")
    return ParseResult (body);
  if (kind == "d")
    return ParseDispute (body);
  if (kind == "s")
    return ParseShow (body);
  if (kind == "c")
    return ParseClaim (body);
  return std::nullopt;
}

} // namespace psirts
