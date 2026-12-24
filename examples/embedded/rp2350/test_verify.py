"""UF2 の不整合と USB 検査の誤受理を、実機を使わずに検出する。"""

import struct
import unittest

from verify import (
    FAMILY, FLASH, RAM, RAM_SIZE, check_serial, check_transform, unpack_uf2,
)


def page(index, total=2, family=FAMILY):
    data = bytearray(512)
    struct.pack_into("<8I", data, 0, 0x0A324655, 0x9E5D5157, 0x2000,
                     FLASH + index * 256, 256, index, total, family)
    data[32:288] = bytes([index]) * 256
    struct.pack_into("<I", data, 508, 0x0AB16F30)
    return data


class MockPort:
    def __init__(self, response=lambda b: b):
        self.received = bytearray()
        self.response = response

    def write(self, packet):
        self.received.extend(packet)
        self.data = b"".join((x * 3 + 1).to_bytes(4, "little") for x in packet)
        return len(packet)

    def read(self, size):
        return self.response(self.data[:size])


class VerificationTests(unittest.TestCase):
    def test_uf2_order_comes_from_the_header(self):
        self.assertEqual(unpack_uf2(page(1) + page(0)), bytes(256) + bytes([1]) * 256)

    def test_rejects_inconsistent_pages(self):
        misplaced = page(1)
        struct.pack_into("<I", misplaced, 12, FLASH)
        for bad in (page(0), page(1, family=0), page(1, total=3), page(1)[:-1], misplaced):
            with self.subTest(header=bad[:32]), self.assertRaises(ValueError):
                unpack_uf2(page(0) + bad)

    def test_corrupted_uf2_headers_are_rejected(self):
        for offset in (0, 4, 8, 12, 16, 20, 24, 28, 508):
            block = page(1)
            block[offset] ^= 1
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                unpack_uf2(page(0) + block)

    def test_thumb_code_must_return_the_computed_value(self):
        # bx lr は入力をそのまま返し、b . は命令数の上限まで分岐し続ける。
        for code in (b"\x70\x47", b"\xfe\xe7"):
            with self.subTest(code=code), self.assertRaisesRegex(ValueError, r"transform\(0\)"):
                check_transform(code, FLASH | 1, RAM + RAM_SIZE)

    def test_serial_covers_each_byte_once(self):
        port = MockPort()
        check_serial(port)
        self.assertEqual(port.received, bytes(range(256)))

    def test_short_write_stops_the_check(self):
        port = MockPort()
        port.write = lambda packet: len(packet) - 1
        with self.assertRaisesRegex(ValueError, "USB への送信"):
            check_serial(port)

    def test_missing_or_wrong_response_fails(self):
        for response in (lambda b: b[:-1], lambda b: bytes(len(b)), lambda b: b[::-1]):
            with self.assertRaises(ValueError):
                check_serial(MockPort(response))


if __name__ == "__main__":
    unittest.main()
