#include "base64.hpp"

#include <gtest/gtest.h>

namespace psirts
{
namespace
{

Bytes
B (const std::string& s)
{
  return Bytes (s.begin (), s.end ());
}

TEST (Base64Tests, KnownTexts)
{
  /* RFC 4648, section 10.  */
  EXPECT_EQ (EncodeBase64 (B ("")), "");
  EXPECT_EQ (EncodeBase64 (B ("f")), "Zg==");
  EXPECT_EQ (EncodeBase64 (B ("fo")), "Zm8=");
  EXPECT_EQ (EncodeBase64 (B ("foo")), "Zm9v");
  EXPECT_EQ (EncodeBase64 (B ("foob")), "Zm9vYg==");
  EXPECT_EQ (EncodeBase64 (B ("fooba")), "Zm9vYmE=");
  EXPECT_EQ (EncodeBase64 (B ("foobar")), "Zm9vYmFy");
  EXPECT_EQ (DecodeBase64 ("Zm9vYmE="), B ("fooba"));
  EXPECT_EQ (DecodeBase64 (""), B (""));
}

TEST (Base64Tests, EveryLengthComesBack)
{
  Bytes bytes;
  for (int n = 0; n < 300; ++n)
    {
      ASSERT_EQ (DecodeBase64 (EncodeBase64 (bytes)), bytes) << n;
      bytes.push_back (static_cast<uint8_t> (n * 37 + 11));
    }
}

TEST (Base64Tests, OnlyOneWayOfWritingBytesIsTaken)
{
  /* Missing or misplaced padding, other alphabets, spaces and line ends.  */
  for (const char* text : {"Zg", "Zg=", "Zg===", "Zm8", "=Zm8", "Zm=8", "Z===", "Zm9v\n", " Zm9v", "Zm9v ",
                           "Zm9-", "Zm9_", "Zm9v====", "Zg==Zg==", "Zm8=Zm8="})
    EXPECT_FALSE (DecodeBase64 (text).has_value ()) << text;

  /* Stray bits in the last letter: "Zh==" would read as "f" too if they were let through.  */
  EXPECT_TRUE (DecodeBase64 ("Zg==").has_value ());
  EXPECT_FALSE (DecodeBase64 ("Zh==").has_value ());
  EXPECT_TRUE (DecodeBase64 ("Zm8=").has_value ());
  EXPECT_FALSE (DecodeBase64 ("Zm9=").has_value ());
}

} // anonymous namespace
} // namespace psirts
