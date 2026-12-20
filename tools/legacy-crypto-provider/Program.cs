// Nagoya legacy cipher provider (v0.4.3).
//
// Isolated local helper process implementing the single narrow operation
// Nagoya needs from a non-Rust cryptographic library: decryption with
// Rijndael-256 in CBC mode and PKCS#7 padding (256-bit blocks; NOT AES).
//
// Scope and hardening (ADR-0005):
//   - stdin/stdout protocol only; no network listener, no database access;
//   - one operation (decrypt); fixed 32-byte key and 32-byte IV;
//   - bounded request frame (<= 65536 ciphertext bytes), strict validation;
//   - errors are reported as status codes, never process crashes;
//   - the Rust side enforces per-request timeouts and kills/restarts us.
//
// Wire format (big-endian):
//   request  := u32 body_len, body
//   body     := version:u8 (=1) op:u8 (=1) key:32 iv:32 ct_len:u32 ct
//   response := u32 body_len, body
//   body     := status:u8 (0 ok, 1 invalid request, 2 decrypt failed,
//               3 internal) payload
//
// `--self-test` verifies the pinned Bouncy Castle build against a published
// Rijndael-256 block-cipher vector and exits.

using System.Buffers.Binary;
using Org.BouncyCastle.Crypto;
using Org.BouncyCastle.Crypto.Engines;
using Org.BouncyCastle.Crypto.Modes;
using Org.BouncyCastle.Crypto.Paddings;
using Org.BouncyCastle.Crypto.Parameters;
using Org.BouncyCastle.Utilities.Encoders;

namespace Nagoya.LegacyCryptoProvider;

internal static class Program
{
    private const byte ProtocolVersion = 1;
    private const byte OperationDecrypt = 1;
    private const int KeyBytes = 32;
    private const int IvBytes = 32;
    private const int MaxCiphertextBytes = 65536;
    private const int MaxFrameBytes = 1 + 1 + KeyBytes + IvBytes + 4 + MaxCiphertextBytes;

    private const byte StatusOk = 0;
    private const byte StatusInvalid = 1;
    private const byte StatusDecryptFailed = 2;
    private const byte StatusInternal = 3;

    private static int Main(string[] args)
    {
        if (args.Length > 0 && args[0] == "--self-test")
            return SelfTest();

        try
        {
            using Stream input = Console.OpenStandardInput();
            using Stream output = Console.OpenStandardOutput();
            Run(input, output);
            return 0;
        }
        catch
        {
            // Fail closed without writing secrets to stderr/stdout.
            return 1;
        }
    }

    private static void Run(Stream input, Stream output)
    {
        Span<byte> lenBuf = stackalloc byte[4];
        while (true)
        {
            if (!ReadExact(input, lenBuf))
                return; // clean EOF between frames

            uint frameLen = BinaryPrimitives.ReadUInt32BigEndian(lenBuf);
            if (frameLen == 0 || frameLen > MaxFrameBytes)
            {
                if (!Drain(input, frameLen) || frameLen == 0)
                    return;
                WriteResponse(output, StatusInvalid, "request size out of bounds"u8);
                continue;
            }

            byte[] frame = new byte[frameLen];
            if (!ReadExact(input, frame))
                return;

            if (!TryParseRequest(frame, out byte[] key, out byte[] iv, out ReadOnlySpan<byte> ciphertext))
            {
                WriteResponse(output, StatusInvalid, "invalid request"u8);
                continue;
            }

            if (ciphertext.Length == 0 || ciphertext.Length % 32 != 0)
            {
                WriteResponse(output, StatusInvalid, "invalid ciphertext length"u8);
                continue;
            }

            try
            {
                byte[] plaintext = Decrypt(ciphertext.ToArray(), key, iv);
                WriteResponse(output, StatusOk, plaintext);
            }
            catch (InvalidCipherTextException)
            {
                WriteResponse(output, StatusDecryptFailed, "padding or ciphertext invalid"u8);
            }
            catch (Exception)
            {
                WriteResponse(output, StatusInternal, "cipher failure"u8);
            }
        }
    }

    private static bool TryParseRequest(
        byte[] frame,
        out byte[] key,
        out byte[] iv,
        out ReadOnlySpan<byte> ciphertext)
    {
        key = Array.Empty<byte>();
        iv = Array.Empty<byte>();
        ciphertext = default;

        if (frame.Length < 2 + KeyBytes + IvBytes + 4)
            return false;
        if (frame[0] != ProtocolVersion || frame[1] != OperationDecrypt)
            return false;

        int offset = 2;
        key = frame.AsSpan(offset, KeyBytes).ToArray();
        offset += KeyBytes;
        iv = frame.AsSpan(offset, IvBytes).ToArray();
        offset += IvBytes;
        uint ctLen = BinaryPrimitives.ReadUInt32BigEndian(frame.AsSpan(offset, 4));
        offset += 4;
        if (ctLen == 0 || ctLen > MaxCiphertextBytes || frame.Length != offset + (int)ctLen)
            return false;
        ciphertext = frame.AsSpan(offset, (int)ctLen);
        return true;
    }

    private static byte[] Decrypt(byte[] ciphertext, byte[] key, byte[] iv)
    {
        IBlockCipher cipher = new CbcBlockCipher(new RijndaelEngine(256));
        PaddedBufferedBlockCipher padded = new PaddedBufferedBlockCipher(cipher, new Pkcs7Padding());
        padded.Init(false, new ParametersWithIV(new KeyParameter(key), iv));

        int outputSize = padded.GetOutputSize(ciphertext.Length);
        byte[] output = new byte[outputSize];
        int written = padded.ProcessBytes(ciphertext, 0, ciphertext.Length, output, 0);
        written += padded.DoFinal(output, written);
        if (written == output.Length)
            return output;
        byte[] result = new byte[written];
        Buffer.BlockCopy(output, 0, result, 0, written);
        return result;
    }

    private static bool ReadExact(Stream input, Span<byte> buffer)
    {
        int read = 0;
        while (read < buffer.Length)
        {
            int n = input.Read(buffer[read..]);
            if (n == 0)
                return false;
            read += n;
        }
        return true;
    }

    private static bool Drain(Stream input, uint length)
    {
        // Bound draining so an abusive frame length cannot stall us forever.
        if (length > 16 * 1024 * 1024)
            return false;
        Span<byte> scratch = stackalloc byte[4096];
        uint remaining = length;
        while (remaining > 0)
        {
            int want = (int)Math.Min(remaining, (uint)scratch.Length);
            int n = input.Read(scratch[..want]);
            if (n == 0)
                return false;
            remaining -= (uint)n;
        }
        return true;
    }

    private static void WriteResponse(Stream output, byte status, ReadOnlySpan<byte> payload)
    {
        Span<byte> header = stackalloc byte[5];
        BinaryPrimitives.WriteUInt32BigEndian(header, (uint)(payload.Length + 1));
        header[4] = status;
        output.Write(header);
        if (!payload.IsEmpty)
            output.Write(payload);
        output.Flush();
    }

    /// <summary>
    /// Known-answer self-test against the published Rijndael-256 test
    /// vector from Brian Gladman's vector set as mirrored in Bouncy
    /// Castle's RijndaelTest (256-bit block, 256-bit key).
    /// </summary>
    private static int SelfTest()
    {
        try
        {
            byte[] key = Hex.Decode("2b7e151628aed2a6abf7158809cf4f3c762e7160f38b4da56a784d9045190cfe");
            byte[] plain = Hex.Decode("3243f6a8885a308d313198a2e03707344a4093822299f31d0082efa98ec4e6c8");
            byte[] expected = Hex.Decode("a49406115dfb30a40418aafa4869b7c6a886ff31602a7dd19c889dc64f7e4e7a");

            IBlockCipher engine = new RijndaelEngine(256);
            engine.Init(true, new KeyParameter(key));
            byte[] encrypted = new byte[32];
            engine.ProcessBlock(plain, 0, encrypted, 0);
            engine.Init(false, new KeyParameter(key));
            byte[] decrypted = new byte[32];
            engine.ProcessBlock(expected, 0, decrypted, 0);

            if (!encrypted.AsSpan().SequenceEqual(expected) || !decrypted.AsSpan().SequenceEqual(plain))
                return 1;
            Console.WriteLine("self-test ok");
            return 0;
        }
        catch
        {
            return 1;
        }
    }
}
