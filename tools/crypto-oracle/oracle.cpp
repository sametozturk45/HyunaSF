// Reference oracle for the Rust port of the legacy packet cipher.
//
// This program compiles the ORIGINAL server `cipher.cpp` (with `private:` opened up so the
// internals can be probed) against the real Crypto++ library and prints deterministic test
// vectors. The Rust crate `hyunasf-crypto` must reproduce every line bit for bit.
//
// Sections (one vector per line, `#` lines are comments):
//   ALGO   <selector> <name> <block_size> <key_length>
//   CTR    <selector> <key_hex> <iv_hex> <plaintext_hex> <ciphertext_hex>
//   SETUP  <polarity> <shared_hex> <encoder_keystream_hex> <decoder_keystream_hex>
//   DH     <label> <hex...>
#include <cassert>
#include <cstdio>
#include <iostream>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

typedef unsigned char BYTE;
#define _IMPROVED_PACKET_ENCRYPTION_

// The patched copies (private -> public) are produced by generate.sh.
#include "cipher_patched.h"
#include "cipher_patched.cpp"

#include <cryptopp/dh.h>
#include <cryptopp/dh2.h>
#include <cryptopp/nbtheory.h>
#include <cryptopp/osrng.h>

using namespace CryptoPP;

static std::string Hex(const unsigned char* data, size_t length) {
  static const char digits[] = "0123456789abcdef";
  std::string text;
  for (size_t i = 0; i < length; ++i) {
    text.push_back(digits[data[i] >> 4]);
    text.push_back(digits[data[i] & 15]);
  }
  return text;
}
static std::string Hex(const SecByteBlock& block) { return Hex(block.BytePtr(), block.size()); }
static std::string Hex(const std::vector<unsigned char>& bytes) { return Hex(bytes.data(), bytes.size()); }

// Small deterministic generator so vectors are reproducible without a seed file.
struct Lcg {
  unsigned long long state;
  explicit Lcg(unsigned long long seed) : state(seed) {}
  unsigned char Next() {
    state = state * 6364136223846793005ULL + 1442695040888963407ULL;
    return (unsigned char)(state >> 33);
  }
  std::vector<unsigned char> Bytes(size_t count) {
    std::vector<unsigned char> out(count);
    for (auto& byte : out) byte = Next();
    return out;
  }
};

static const char* kNames[] = {"default(Twofish)", "RC6", "MARS", "Twofish", "Serpent", "CAST256", "IDEA",
                               "3DES-EDE2", "Camellia", "SEED", "RC5", "Blowfish", "TEA", "SHACAL2"};

static void EmitAlgorithmVectors() {
  Lcg rng(1);
  for (int selector = 0; selector < BlockCipherAlgorithm::kMaxAlgorithms; ++selector) {
    std::unique_ptr<BlockCipherAlgorithm> algorithm(BlockCipherAlgorithm::Pick(selector));
    const size_t key_length = algorithm->GetDefaultKeyLength();
    const size_t block_size = algorithm->GetBlockSize();
    printf("ALGO %d %s %zu %zu\n", selector, kNames[selector], block_size, key_length);

    // Several vectors per algorithm, long enough to cross many counter increments
    // (the byte counter carries into the next byte after 256 blocks).
    for (int round = 0; round < 3; ++round) {
      std::vector<unsigned char> key = rng.Bytes(key_length), iv = rng.Bytes(block_size);
      if (round == 2) std::fill(iv.begin(), iv.end(), 0xFF);  // counter wrap-around
      std::vector<unsigned char> plaintext = rng.Bytes(round == 0 ? 37 : 3000);
      std::vector<unsigned char> ciphertext = plaintext;
      std::unique_ptr<SymmetricCipher> encoder(algorithm->CreateEncoder(key.data(), key.size(), iv.data()));
      encoder->ProcessData(ciphertext.data(), ciphertext.data(), ciphertext.size());
      printf("CTR %d %s %s %s %s\n", selector, Hex(key).c_str(), Hex(iv).c_str(), Hex(plaintext).c_str(),
             Hex(ciphertext).c_str());
    }
  }
}

// Key agreement whose shared secret is injected, to exercise the real Cipher::SetUp.
class FixedSecretAgreement : public KeyAgreement {
 public:
  explicit FixedSecretAgreement(const std::vector<unsigned char>& secret) { shared_.Assign(secret.data(), secret.size()); }
  size_t Prepare(void*, size_t*) override { return 0; }
  bool Agree(size_t, const void*, size_t) override { return true; }
};

static void EmitSetupVectors() {
  Lcg rng(2);
  // Enough random secrets that every (hint_0, hint_1) algorithm pair class is hit many times.
  for (int index = 0; index < 120; ++index) {
    std::vector<unsigned char> secret = rng.Bytes(256);
    for (int polarity = 0; polarity < 2; ++polarity) {
      Cipher cipher;
      cipher.key_agreement_ = new FixedSecretAgreement(secret);
      bool ok = cipher.SetUp(polarity != 0);
      assert(ok);
      (void)ok;
      std::vector<unsigned char> encoder_stream(150, 0), decoder_stream(150, 0);
      cipher.encoder_->ProcessData(encoder_stream.data(), encoder_stream.data(), encoder_stream.size());
      cipher.decoder_->ProcessData(decoder_stream.data(), decoder_stream.data(), decoder_stream.size());
      printf("SETUP %d %s %s %s\n", polarity, Hex(secret).c_str(), Hex(encoder_stream).c_str(), Hex(decoder_stream).c_str());
      cipher.CleanUp();
    }
  }
}

static void EmitDiffieHellmanVectors() {
  Integer p("0xB10B8F96A080E01DDE92DE5EAE5D54EC52C99FBCFB06A3C69A6A9DCA52D23B616073E28675A23D189838EF1E2EE652C013ECB4AEA906112324975C3CD49B83BFACCBDD7D90C4BD7098488E9C219A73724EFFD6FAE5644738FAA31A4FF55BCCC0A151AF5F0DC8B4BD45BF37DF365C1A65E68CFDA76D4DA708DF1FB2BC2E4A4371");
  Integer g("0xA4D1CBD5C3FD34126765A442EFB99905F8104DD258AC507FD6406CFF14266D31266FEA1E5C41564B777E690F5504F213160217B4B01B886A5E91547F9E2749F4D7FBD7D3B9A92EE1909D0D2263F80A76A6A24C087A091F531DBF0A0169B6A28AD662A4D18E73AFA32D779D5918D08BC8858F4DCEF97C2A24855E6EEB22B3B2E5");
  Integer q("0xF518AA8781A8DF278ABA4E7D64B7CB9D49462353");

  DH dh;
  dh.AccessGroupParameters().Initialize(p, q, g);
  DH2 dh2(dh);
  printf("DH sizes static_private=%zu ephemeral_private=%zu static_public=%zu ephemeral_public=%zu agreed=%zu\n",
         (size_t)dh2.StaticPrivateKeyLength(), (size_t)dh2.EphemeralPrivateKeyLength(),
         (size_t)dh2.StaticPublicKeyLength(), (size_t)dh2.EphemeralPublicKeyLength(), (size_t)dh2.AgreedValueLength());

  AutoSeededRandomPool unused_rng;  // public-key derivation does not consume randomness
  Lcg rng(3);
  for (int index = 0; index < 6; ++index) {
    // Two parties, fixed private scalars (first byte < 0xF5 keeps them below q).
    SecByteBlock a_static(dh2.StaticPrivateKeyLength()), a_eph(dh2.EphemeralPrivateKeyLength());
    SecByteBlock b_static(dh2.StaticPrivateKeyLength()), b_eph(dh2.EphemeralPrivateKeyLength());
    for (SecByteBlock* key : {&a_static, &a_eph, &b_static, &b_eph}) {
      std::vector<unsigned char> bytes = rng.Bytes(key->size());
      bytes[0] = (bytes[0] % 0xE0) + 1;
      key->Assign(bytes.data(), bytes.size());
    }
    SecByteBlock a_static_pub(dh2.StaticPublicKeyLength()), a_eph_pub(dh2.EphemeralPublicKeyLength());
    SecByteBlock b_static_pub(dh2.StaticPublicKeyLength()), b_eph_pub(dh2.EphemeralPublicKeyLength());
    dh.GeneratePublicKey(unused_rng, a_static, a_static_pub);
    dh.GeneratePublicKey(unused_rng, a_eph, a_eph_pub);
    dh.GeneratePublicKey(unused_rng, b_static, b_static_pub);
    dh.GeneratePublicKey(unused_rng, b_eph, b_eph_pub);

    SecByteBlock agreed_a(dh2.AgreedValueLength()), agreed_b(dh2.AgreedValueLength());
    bool ok_a = dh2.Agree(agreed_a, a_static, a_eph, b_static_pub, b_eph_pub);
    bool ok_b = dh2.Agree(agreed_b, b_static, b_eph, a_static_pub, a_eph_pub);
    assert(ok_a && ok_b && agreed_a == agreed_b);
    printf("DH agreement %s %s %s %s %s %s %s %s %s\n", Hex(a_static).c_str(), Hex(a_eph).c_str(),
           Hex(b_static).c_str(), Hex(b_eph).c_str(), Hex(a_static_pub).c_str(), Hex(a_eph_pub).c_str(),
           Hex(b_static_pub).c_str(), Hex(b_eph_pub).c_str(), Hex(agreed_a).c_str());
  }

  // Hostile peer public keys: record whether the original accepts them.
  SecByteBlock my_static(dh2.StaticPrivateKeyLength()), my_eph(dh2.EphemeralPrivateKeyLength());
  std::vector<unsigned char> bytes = rng.Bytes(20);
  bytes[0] = 0x42;
  my_static.Assign(bytes.data(), 20);
  my_eph.Assign(bytes.data(), 20);
  SecByteBlock good_pub(128);
  dh.GeneratePublicKey(unused_rng, my_eph, good_pub);

  struct Candidate { const char* label; Integer value; };
  Candidate candidates[] = {
      {"zero", Integer::Zero()},
      {"one", Integer::One()},
      {"two_not_in_subgroup", Integer(2)},
      {"p_minus_one", p - 1},
      {"p", p},
      {"p_plus_one", p + 1},
      {"too_large_for_128_bytes", Integer::Power2(1024) + 5},
  };
  for (const Candidate& candidate : candidates) {
    SecByteBlock hostile(128);
    bool encodable = candidate.value.ByteCount() <= 128;
    if (encodable) candidate.value.Encode(hostile, 128);
    const char* verdict = "accept";
    try {
      SecByteBlock agreed(dh2.AgreedValueLength());
      // Hostile value in the static slot, then in the ephemeral slot.
      bool ok1 = encodable && dh2.Agree(agreed, my_static, my_eph, hostile, good_pub);
      bool ok2 = encodable && dh2.Agree(agreed, my_static, my_eph, good_pub, hostile);
      verdict = (ok1 && ok2) ? "accept" : "reject";
    } catch (const Exception&) {
      verdict = "reject";
    }
    printf("DH hostile %s %s\n", candidate.label, verdict);
  }
}

// Live interop: the ORIGINAL C++ Cipher plays the game client (polarity == true) while a
// Rust test drives the server side through stdin/stdout. Keys are random on both ends.
//   C++ -> Rust:  CLIENT_BLOB <hex>, CIPHERTEXT <hex>, PLAINTEXT <hex>
//   Rust -> C++:  SERVER_BLOB <hex>, CIPHERTEXT2 <hex>
static std::vector<unsigned char> FromHex(const std::string& text) {
  std::vector<unsigned char> bytes;
  for (size_t i = 0; i + 1 < text.size(); i += 2) bytes.push_back((unsigned char)std::stoi(text.substr(i, 2), nullptr, 16));
  return bytes;
}

static std::string ReadField(const char* expected_tag) {
  std::string tag, value;
  std::cin >> tag >> value;
  assert(tag == expected_tag);
  (void)expected_tag;
  return value;
}

static int RunInterop() {
  Cipher client;
  unsigned char blob[256];
  size_t blob_length = sizeof(blob);
  size_t agreed_length = client.Prepare(blob, &blob_length);
  assert(agreed_length == 256 && blob_length == 256);
  printf("CLIENT_BLOB %s\n", Hex(blob, blob_length).c_str());
  fflush(stdout);

  std::vector<unsigned char> server_blob = FromHex(ReadField("SERVER_BLOB"));
  bool activated = client.Activate(true, agreed_length, server_blob.data(), server_blob.size());
  assert(activated);
  (void)activated;

  // Client -> server direction.
  std::vector<unsigned char> message(300);
  for (size_t i = 0; i < message.size(); ++i) message[i] = (unsigned char)(i * 13 + 5);
  client.Encrypt(message.data(), message.size());
  printf("CIPHERTEXT %s\n", Hex(message).c_str());
  fflush(stdout);

  // Server -> client direction.
  std::vector<unsigned char> reply = FromHex(ReadField("CIPHERTEXT2"));
  client.Decrypt(reply.data(), reply.size());
  printf("PLAINTEXT %s\n", Hex(reply).c_str());
  fflush(stdout);
  return 0;
}

int main(int argc, char** argv) {
  if (argc > 1 && std::string(argv[1]) == "interop") return RunInterop();
  printf("# generated by tools/crypto-oracle (Crypto++ %d)\n", CRYPTOPP_VERSION);
  EmitAlgorithmVectors();
  EmitSetupVectors();
  EmitDiffieHellmanVectors();
  return 0;
}
