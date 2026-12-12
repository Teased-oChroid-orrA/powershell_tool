"""python -m unittest discover -s scripts -p test_webview2_runtime.py (no network)."""
import json
import unittest

import webview2_runtime as wv

BASE = "https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/0000-aaaa/"


class Runtime(unittest.TestCase):
    def test_addresses_are_read_from_the_page_payload_by_version_and_architecture(self):
        name = "Microsoft.WebView2.FixedVersionRuntime.1.2.3.4.x64.cab"
        page = ('"x64","' + BASE + name + '"').replace("/", "\\u002F")
        self.assertEqual(wv.offered(page), {("1.2.3.4", "x64"): BASE + name})
        self.assertEqual(wv.offered("https://example.com/" + name), {}, "only Microsoft's download host")

    def test_the_pin_is_complete_and_a_different_download_is_refused(self):
        pin = json.loads(wv.PIN.read_text())
        self.assertRegex(pin["sha256"], r"^[0-9a-f]{64}$")
        wv.check(pin, pin["size"], pin["sha256"])
        for size, digest in ((pin["size"] + 1, pin["sha256"]), (pin["size"], "0" * 64)):
            with self.assertRaises(SystemExit):
                wv.check(pin, size, digest)

    def test_no_download_address_is_committed(self):
        for source in (wv.PIN, wv.PIN.with_name("webview2_runtime.py")):
            self.assertEqual(wv.offered(source.read_text()), {}, source.name)


if __name__ == "__main__":
    unittest.main()
