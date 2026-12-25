"""Exercise the validator against disposable desktop and GUI source trees."""

import io
import json
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory

from check_translations import check


class TranslationTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.desktop = Path(tmp.name) / "desktop"
        self.locales = self.desktop / "locales"
        self.locales.mkdir(parents=True)
        self.tray = self.desktop / "src/tray_windows.rs"
        self.gui = self.desktop.parent / "gui/src/main.rs"
        for path in (self.tray, self.gui):
            path.parent.mkdir(parents=True)
        english = {
            "language.name": "English",
            "app.title": "Title",
            "app.info": "%{name}: %{value} (%{value})",
        }
        (self.locales / "en.json").write_text(json.dumps(english), encoding="utf-8")

    def validate(self):
        with redirect_stdout(io.StringIO()) as output:
            check(self.desktop)
        return output.getvalue()

    def test_nested_calls_and_non_code(self):
        self.gui.write_text(r'''
            // t!("ignored.comment")
            /* t!("ignored.block") */
            let example = r#"t!("ignored.raw")"#;
            let text = "t!(\"ignored.string\")";
            crate::t! {
                "app.info",
                value = format!("), fake = {}", f([1, 2], ')')),
                name = if ready { t!["app.title",] } else { fallback() },
            }
            rust_i18n::t!(key);
            rust_i18n::t!("language.name", locale = code);
        ''', encoding="utf-8")
        self.validate()

    def test_shared_macro_requires_literal_key(self):
        self.gui.write_text('t!(key)', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "expected a double-quoted t! key"):
            self.validate()

    def test_missing_nested_key(self):
        self.tray.write_text('t!("app.info", value = 1,\n name = t!("app.typo"))', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, r"tray_windows.rs:2: missing English key: 'app.typo'"):
            self.validate()

    def test_wrong_missing_extra_and_duplicate_arguments(self):
        for args in ("typo = 2", "", "value = 2, extra = 3", "value = 2, name = 3"):
            with self.subTest(args=args):
                self.gui.write_text(f't!(\n "app.info", name = f(a, b),\n {args})', encoding="utf-8")
                with self.assertRaisesRegex(ValueError, r"main.rs:1: app.info: expected arguments"):
                    self.validate()

    def test_rejects_malformed_catalogs_and_unknown_keys(self):
        path = self.locales / "fr.json"
        for source, reason in [
            ('{"language.name": "A",}', "line 1 column"),
            ('{"language.name": "A", "language.name": "B"}', "duplicate key"),
            ('{"app.title": "Title"}', "language.name"),
            ('{"language.name": " "}', "nonempty string"),
            ('{"language.name": "A", "app.title": 1}', "nonempty string"),
            ('{"language.name": "A", "app.typo": "Title"}', "unknown key"),
            ('{"language.name": "A", "app.info": "{name}"}', "placeholders"),
        ]:
            with self.subTest(source=source):
                path.write_text(source, encoding="utf-8")
                with self.assertRaisesRegex(ValueError, reason):
                    self.validate()

    def test_locale_filenames_and_regional_fallback(self):
        catalog = '{"language.name": "Test"}'
        for name in ("pt.json", "pt-BR.json", "zh-Hant-TW.json", "es-419.json"):
            (self.locales / name).write_text(catalog, encoding="utf-8")
        self.assertIn("pt-BR: 1/3 (33.3%)", self.validate())
        for name in ("pt_BR.json", "pt-br.json", "zh-hant.json", "fr.yaml"):
            with self.subTest(name=name):
                path = self.locales / name
                path.write_text(catalog, encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "expected a locale filename"):
                    self.validate()
                path.unlink()

    def test_partial_catalog_and_placeholder_counts(self):
        catalog = {"language.name": "Test", "app.info": "%{value} %{name} %{value}"}
        path = self.locales / "fr.json"
        path.write_text(json.dumps(catalog), encoding="utf-8")
        self.assertIn("fr: 2/3 (66.7%)\n  Missing (uses fallback): app.title", self.validate())
        catalog["app.info"] = "%{name} %{value}"
        path.write_text(json.dumps(catalog), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "fr.json: app.info: expected placeholders"):
            self.validate()


if __name__ == "__main__":
    unittest.main()
