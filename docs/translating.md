# Translate the dashboard and tray

The dashboard and tray share [one catalog per language](../desktop/locales/).
English is the reference and currently the only bundled language, so the
language selector is hidden. Catalogs are embedded at build time; copying
a JSON file beside an installed app won't add a language.

Partial translations are welcome. **Omit untranslated keys** instead of
leaving values blank or copying English. For each missing message the app
tries progressively less specific language tags, then English. For example,
`pt-BR` uses `pt` if it has the message, otherwise `en`.

## Submit a translation

1. Open [`desktop/locales/`](../desktop/locales/) on GitHub. Edit your language's
   JSON file, or use **Add file → Create new file**. Use a language tag such as
   `tr.json`, `pt-BR.json`, `es-419.json` or `zh-Hant-TW.json`. Use two or three
   lowercase letters for the language, optionally a four-letter script in
   title case and a region (two uppercase letters or three digits). Separate
   parts with hyphens, not underscores.
2. Use [`en.json`](../desktop/locales/en.json) as your template. Keep the keys
   on the left unchanged. Set the required `language.name` to the language's own name,
   then translate the values on the right. A small valid example for `tr.json`:

   ```json
   {
     "language.name": "Türkçe",
     "action.charge_full": "Tam şarj et",
     "action.resume": "Sınırlamaya devam et",
     "check.countdown": "Sonraki kontrole %{seconds} sn kaldı. Pil verileri gecikebilir."
   }
   ```

3. Keep every placeholder exactly as written, including the percent sign.
   You can move `%{seconds}` or reorder `%{charge}` and `%{mode}` to fit the
   sentence. Don't translate their names, add or drop repetitions, or use
   braces for anything else. Use UTF-8 and double quotes, with no duplicate
   keys, comments or trailing commas.
4. Open a pull request with just the language file. Mention anything that
   needs a second opinion. The Linux desktop CI job validates the files and
   lists missing keys without failing the check. Run it locally with Python 3.9+
   and no extra packages:

   ```sh
   python3 desktop/check_translations.py
   ```

## Meaning matters

- **Charge to full** requests a temporary pause in limiting, not a permanent
  change to the thresholds. A request is not confirmation from the service.
- `action.resume` restores **charge limiting**. In contrast, `settings.resume`
  is the lower threshold where **charging** resumes. Neither starts the service.
- **Start tray at login** and **Start service at boot** are separate.
- Keep the firmware names **Auto**, **Inhibit** and **Hold** recognizable.
  Preserve warnings, negations and uncertainty: Hold may only slow charging,
  and firmware readback alone does not establish safety or compatibility.
  If unsure, omit the message and ask for review.
- Reviewers should compare safety warnings, consent and confirmation dialogs
  against the English meaning. Automated checks cannot verify that meaning.

See [how it works](how-it-works.md) for context. CLI output, logs, firmware
identifiers and raw system errors are not translation keys.

## For developers

Add new desktop messages to `desktop/locales/en.json` with scoped, stable keys
and use the shared macro at the point where the message is created:

```rust
use hp_charge_limit_desktop::t;

let label = t!("battery.health");
let countdown = t!("check.countdown", seconds = seconds);
```

Use whole messages and named parameters, not concatenated fragments or
lookups of formatted English text. The checker expects a double-quoted
literal key and one argument per distinct English placeholder, even if the
placeholder appears twice. Keep keys for spelling fixes; if the
meaning changes, use a new key and remove the old one from all catalogs
so outdated translations aren't shown. No other translations are required
to ship a new English message.

To try a translation, [build all three binaries](desktop.md#build-from-source) in the same target directory
so the dashboard, tray and CLI can find each other. Rebuild and restart both
desktop processes after catalog edits. With two or more languages, switch
under **Preferences & help → Language** and check the tray on its next
five-second poll. Reopen the dashboard to check persistence. No service
installation is needed.
