# ‏Scafflare

‏[![Telegram Channel](https://img.shields.io/badge/کانال_تلگرام-Telegram-2CA5E0?logo=telegram&logoColor=white)](https://t.me/captaincode_tech)

‏[English](README.md) | **فارسی**

‏**Scafflare** یک CLI سریع و standalone در Rust برای ساخت backendهای Node.js/TypeScript با Recipeهای YAML ترکیب‌پذیر است. هسته نسبت به زبان و framework بی‌طرف است: Express، Hono، Drizzle و ابزارهای کیفیت صرفاً Recipe هستند، نه وابستگی‌های hard-coded هسته.

> ‏امنیت پیش‌فرض: Recipeها داده هستند. Scafflare هیچ command خارجی را خودکار اجرا نمی‌کند؛ اجرای validation commandهای اعلام‌شده فقط با `--run-commands` ممکن است.

## ‏نصب

‏برای ساخت از source به Rust Stable نیاز دارید:

```bash
git clone https://github.com/captaincode-tech/scafflare.git
cd scafflare
cargo build --release
./target/release/scafflare --help
```

‏Binary تولیدشده در `target/release/scafflare` روی Linux، macOS و Windows قابل انتشار است. در Windows نام فایل `scafflare.exe` خواهد بود.

## ‏شروع سریع

‏نمونهٔ کامل Express + Clean Architecture + SQLite/LibSQL + Drizzle را ایجاد کنید:

```bash
scafflare init todo-api \
  --non-interactive \
  --set framework=express \
  --set architecture=clean \
  --set database=sqlite \
  --set pino_enabled=true \
  --set vitest_enabled=true \
  --set biome_enabled=true \
  --set hooks_enabled=true \
  --set github_actions_enabled=true \
  --yes

cd todo-api
npm install
npm run db:push
npm run typecheck
npm run lint
npm test
npm run build
npm run dev
```

‏برای wizard تعاملی، فقط `scafflare init todo-api` را اجرا کنید. قبل از هر تغییر، preview فایل‌ها نمایش داده می‌شود. برای automation باید `--yes` را صریحاً وارد کنید.

‏![Scafflare init → build → health-check demo](docs/assets/scafflare-demo.gif)

## ‏دستورات

| ‏دستور | ‏کاربرد |
|---|---|
| ‏`scafflare init <project-name>` | ‏ایجاد پروژه با wizard یا flagهای non-interactive (با پشتیبانی از `--dry-run` و `--diff`) |
| ‏`scafflare add <recipe...>` | ‏افزودن Recipe به پروژهٔ مدیریت‌شده (با پشتیبانی از `--dry-run` و `--diff`) |
| ‏`scafflare remove <recipe>` | ‏حذف ایمن Recipe و فایل‌های exclusively-owned و بدون تغییر کاربر |
| ‏`scafflare upgrade` | ‏ارتقای Recipeهای نصب‌شده با merge سه‌طرفه و حفظ تغییرات کاربر |
| ‏`scafflare status` | ‏نمایش Recipeهای قدیمی، فایل‌های تغییرکرده و conflictهای حل‌نشده |
| ‏`scafflare diff [paths...]` | ‏نمایش diff تغییرات محلی نسبت به `.scafflare/base/` (با `--exit-code` و `--json`) |
| ‏`scafflare info <recipe>` | ‏نمایش جزئیات، متغیرها، promptها، وابستگی‌ها و فایل‌های هر Recipe |
| ‏`scafflare list` | ‏نمایش Recipeهای موجود (`--verbose` برای نسخه و entrypoint) |
| ‏`scafflare doctor` | ‏بررسی Node/npm و lockfile پروژه |
| ‏`scafflare validate` | ‏بررسی lockfile و نسخهٔ Recipeهای نصب‌شده |
| ‏`scafflare recipe validate <path>` | ‏اعتبارسنجی recipe.yaml و templateهای مرجع |
| ‏`scafflare completions <shell>` | ‏تولید اسکریپت تکمیل خودکار برای شل‌های `bash`، `zsh`، `fish`، `powershell` و `elvish` |

‏گزینه‌های global `--json` و `--quiet` برای CI و automation موجود هستند. خروجی `--json` فقط به stdout نوشته می‌شود. `--run-commands` commandهای validation در فرم آرایه‌ای YAML را بعد از commit اجرا می‌کند؛ commandهای shell-like هرگز اجرا نمی‌شوند.

## ‏Recipeهای رسمی 0.1

| ‏دسته | ‏Recipeها |
|---|---|
| ‏Runtime و زبان | ‏`node`، `typescript` |
| ‏HTTP | ‏`express`، `hono` |
| ‏معماری | ‏`architecture-minimal`، `architecture-layered`، `architecture-clean` |
| ‏Data | ‏`sqlite-libsql`، `drizzle` |
| ‏قابلیت‌ها | ‏`zod`، `pino` |
| ‏کیفیت | ‏`vitest`، `biome`، `husky-lint-staged`، `github-actions` |

‏انتخاب **Clean + SQLite** به‌صورت خودکار `zod` را اضافه می‌کند و Todo CRUD واقعی در مسیر `Route → Controller → Service → Repository Interface → Drizzle Repository → Database` تولید می‌شود.

## ‏ارتقای پروژه‌ها

‏Recipeها به‌مرور بهتر می‌شوند. `scafflare upgrade` پروژه را **بدون از دست رفتن تغییرات شما** به‌روز می‌کند: برای هر فایل مدیریت‌شده سه نسخه مقایسه می‌شود، یعنی render خالصِ ثبت‌شده در آخرین اجرا (*base* در `.scafflare/base/`)، فایل فعلی شما و render جدید.

```bash
scafflare status                    # چه چیزی قدیمی، تغییرکرده یا conflict دارد؟
scafflare upgrade --dry-run --diff  # پیش‌نمایش دقیق تغییرات
scafflare upgrade                   # اعمال (با تأیید؛ در CI از --yes استفاده کنید)
```

| ‏وضعیت | ‏نتیجه |
|---|---|
| ‏فایل را تغییر نداده‌اید | ‏به template جدید به‌روز می‌شود |
| ‏template عوض نشده | ‏تغییرات شما حفظ می‌شود |
| ‏هر دو تغییر کرده‌اند، در بخش‌های متفاوت | ‏merge می‌شود؛ JSON (مثل `package.json`) کلید‌به‌کلید merge می‌شود |
| ‏هر دو یک بخش را تغییر داده‌اند | ‏**conflict**؛ به‌طور پیش‌فرض هیچ فایلی نوشته نمی‌شود و همهٔ conflictها گزارش می‌شوند (exit code 2) |
| ‏فایلی را حذف کرده‌اید که template بدون تغییر هنوز می‌سازد | ‏حذف شما حفظ می‌شود |
| ‏template دیگر فایلی را که ویرایش کرده‌اید تولید نمی‌کند | ‏فایل روی دیسک می‌ماند و دیگر مدیریت نمی‌شود |

‏با `--conflicts markers` در فایل‌های متنی markerهای شبیه git نوشته می‌شود و برای JSON و فایل‌هایی که Scafflare نساخته، فایل کناری `<file>.scafflare-new` ساخته می‌شود. `scafflare status` این فایل‌ها را conflicted نشان می‌دهد و تا زمان حل شدن، `upgrade` و `add` ادامه نمی‌دهند. با `--set KEY=VALUE` مقدار متغیرهای جدید Recipeهای تازه را بدهید. پوشهٔ `.scafflare/` را در version control نگه دارید؛ پروژه‌های ساخته‌شده با 0.1 خودکار migrate می‌شوند.

‏کد خروج: `0` موفق، `1` خطا، `2` conflict (یا یافتهٔ `status --exit-code`). خروجی `--json` یک envelope پایدار با `ok`، `from`، `to`، `plan`، `outcomes` و `conflicts` است.

## ‏ساخت Recipe جدید

‏هر Recipe یک پوشه با `recipe.yaml` و templateهای زیر `templates/` است:

```text
recipes/custom/example/
├── recipe.yaml
└── templates/
    └── src/example.ts.jinja
```

```yaml
schema_version: 1
metadata:
  name: example
  version: 0.1.0
  description: An example extension
variables:
  enabled: true
depends_on: [typescript]
conflicts: []
files:
  - source: templates/src/example.ts.jinja
    destination: src/example.ts
    strategy: create
    when: "enabled"
validation_commands:
  - [npm, run, typecheck]
post_generation_instructions:
  - Review the generated example module.
```

‏مسیرهای `source` و `destination` باید relative و فاقد `..`، مسیر absolute یا prefix ویندوز باشند. Strategyهای پشتیبانی‌شده `create`، `replace`، `merge_json`، `skip` و `fail` هستند. `merge_json` همیشه merge ساختاریافته انجام می‌دهد و string injection در `package.json` یا `tsconfig.json` ندارد.

‏برای آزمایش یک Recipe محلی:

```bash
scafflare recipe validate recipes/custom/example/recipe.yaml
```

‏جزئیات چرخهٔ generation، lockfile و مدل امنیتی در [معماری](docs/architecture.md) آمده است.

## ‏توسعه و quality gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
scripts/verify-fixtures.sh
scripts/verify-upgrade.sh
cargo audit
```

‏CI پروژه همین گیت‌ها را روی Linux، macOS و Windows اجرا می‌کند و binaryهای release را artifact می‌کند. همچنین Recipeهای رسمی و شش fixture پشتیبانی‌شده را تولید، با `npm audit --omit=dev` بررسی، typecheck، lint، test و build می‌کند. گزارش اجرای واقعی fixtureها و CRUD در [گزارش اعتبارسنجی](docs/validation-report.md) ثبت شده است.

## ‏وضعیت MVP و محدودیت‌ها

‏Registry آنلاین، signature verification، pluginهای native، Laravel/Python/Go، Prisma و Docker عمداً خارج از scope نسخهٔ فعلی هستند. registry abstraction و Recipeهای bundle شده، مبنای توسعهٔ بعدی را فراهم کرده‌اند. حذف Recipe وابستگی‌های package manager را از manifest پاک‌سازی نمی‌کند؛ این محدودیت برای جلوگیری از حذف ناامن dependencyهای اشتراکی در بخش Roadmap ثبت شده است.

## ‏مشارکت و امنیت

‏راهنمای [مشارکت](CONTRIBUTING.md)، [Code of Conduct](CODE_OF_CONDUCT.md)، [تغییرات](CHANGELOG.md) و [سیاست امنیتی](SECURITY.md) را پیش از ایجاد Pull Request مطالعه کنید. آسیب‌پذیری‌ها را هرگز به‌صورت issue عمومی گزارش نکنید.

## ‏مجوز

‏Scafflare تحت [MIT License](LICENSE) منتشر می‌شود.
