#include "base64.hpp"

namespace psirts
{

namespace
{

const char LETTERS[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/** A letter's six bits, or -1.  */
int
Value (const char c)
{
  if (c >= 'A' && c <= 'Z')
    return c - 'A';
  if (c >= 'a' && c <= 'z')
    return c - 'a' + 26;
  if (c >= '0' && c <= '9')
    return c - '0' + 52;
  if (c == '+')
    return 62;
  if (c == '/')
    return 63;
  return -1;
}

} // anonymous namespace

std::optional<Bytes>
DecodeBase64 (const std::string& text)
{
  if (text.size () % 4 != 0)
    return std::nullopt;

  Bytes out;
  out.reserve (text.size () / 4 * 3);
  for (size_t i = 0; i < text.size (); i += 4)
    {
      const bool last = (i + 4 == text.size ());
      /* How many of the four are letters: padding may only end the text.  */
      int letters = 4;
      if (last && text[i + 3] == '=')
        letters = (text[i + 2] == '=' ? 2 : 3);

      uint32_t bits = 0;
      for (int j = 0; j < 4; ++j)
        {
          int v = 0;
          if (j < letters)
            {
              v = Value (text[i + j]);
              if (v < 0)
                return std::nullopt;
            }
          bits = (bits << 6) | static_cast<uint32_t> (v);
        }

      /* Bits past the bytes written must be zero.  */
      if (letters == 2 && (bits & 0xFFFF) != 0)
        return std::nullopt;
      if (letters == 3 && (bits & 0xFF) != 0)
        return std::nullopt;

      out.push_back (static_cast<uint8_t> (bits >> 16));
      if (letters > 2)
        out.push_back (static_cast<uint8_t> (bits >> 8));
      if (letters > 3)
        out.push_back (static_cast<uint8_t> (bits));
    }
  return out;
}

std::string
EncodeBase64 (const Bytes& bytes)
{
  std::string out;
  out.reserve ((bytes.size () + 2) / 3 * 4);
  for (size_t i = 0; i < bytes.size (); i += 3)
    {
      const size_t have = std::min<size_t> (3, bytes.size () - i);
      uint32_t bits = 0;
      for (size_t j = 0; j < 3; ++j)
        bits = (bits << 8) | (j < have ? bytes[i + j] : 0u);
      out.push_back (LETTERS[(bits >> 18) & 63]);
      out.push_back (LETTERS[(bits >> 12) & 63]);
      out.push_back (have > 1 ? LETTERS[(bits >> 6) & 63] : '=');
      out.push_back (have > 2 ? LETTERS[bits & 63] : '=');
    }
  return out;
}

} // namespace psirts
