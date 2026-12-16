#ifndef PSIRTS_BASE64_HPP
#define PSIRTS_BASE64_HPP

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace psirts
{

using Bytes = std::vector<uint8_t>;

/**
 * Bytes from base64 (the usual alphabet, with padding), or nothing if the text is not the one way of writing
 * them.  Every node must take or refuse a move alike, and a move's hash is over its text, so a second way of
 * writing the same bytes is refused: no spaces or line ends, padding where it is due and nowhere else, and no
 * stray bits in the last letter.
 */
std::optional<Bytes> DecodeBase64 (const std::string& text);

/** Base64 of bytes, as DecodeBase64 reads it.  */
std::string EncodeBase64 (const Bytes& bytes);

} // namespace psirts

#endif
