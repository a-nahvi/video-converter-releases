# ساخت و انتشار نسخه‌های ویندوز و لینوکس

شمارهٔ نسخه را در `desktop/src-tauri/tauri.conf.json` و `desktop/src-tauri/Cargo.toml` افزایش دهید و `Cargo.lock` را با Cargo هماهنگ کنید. لینک‌های دانلود را در هر دو README به همان شماره ببرید. گردش ساخت GitHub Actions ویندوز و سه بستهٔ لینوکس را از همان سورس می‌سازد و آزمایش می‌کند. [گردش ساخت](../../.github/workflows/desktop.yml)

## ساخت لینوکس x64

ساخت رسمی روی Ubuntu 22.04 x64 انجام می‌شود. Rust 1.98.1 و Tauri CLI 2.11.4 را نصب کنید، سپس از ریشهٔ پروژه اجرا کنید.

```bash
sudo apt-get update
sudo apt-get install build-essential curl file pkg-config nasm libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev librsvg2-dev librsvg2-bin libfuse2 patchelf rpm \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
bash desktop/installer/build-linux.sh
```

اسکریپت، سورس FFmpeg و کدک‌های H.264، VP9 و Opus را با SHA-256 ثابت بررسی می‌کند و موتور تبدیل را همراه هر سه بسته می‌سازد. `desktop/dist` شامل AppImage، DEB، RPM و آرشیو سورس موتور لینوکس است. همین چهار فایل در خروجی `video-converter-linux-x64` در GitHub Actions هم در دسترس‌اند. [تنظیمات AppImage در Tauri](https://v2.tauri.app/distribute/appimage/)

## آماده‌سازی آیکن‌های انتشار

در نسخهٔ کاری ناشر، از SVGهای منتخب Iconly خروجی PNG رندر کنید. اسکریپت اطلس‌های انیمیشن را هم کنار PNGها قرار می‌دهد. مسیر خروجی در Git نادیده گرفته می‌شود. آیکن برنامه را در `desktop/frontend/vendor/app-icon.png` و `desktop/src-tauri/icons/icon.png` قرار دهید. ویندوز برای نصب‌کننده به `desktop/src-tauri/icons/icon.ico` هم نیاز دارد.

```bash
bash desktop/installer/render-iconly.sh "/path/to/publisher-artwork" desktop/frontend/vendor/iconly
VC_PUBLISHER_BUILD=1 bash desktop/installer/build-linux.sh
```

بسته‌های رسمی و ساخت GitHub Actions از یک سورس برنامه استفاده می‌کنند. فایل‌های رندرشده فقط در محیط بسته‌بندی ناشر آماده می‌شوند.

## ساخت ویندوز و امضای انتشار

چهار فایل لینوکس را در `desktop/dist` روی سیستم ویندوز ناشر قرار دهید. سپس از ریشهٔ پروژه در PowerShell 7 اجرا کنید.

```powershell
.\desktop\installer\prepare-ffmpeg.ps1
.\desktop\installer\build-release.ps1 -Notes 'توضیحات این نسخه'
.\desktop\installer\publish-github-release.ps1 -ReleaseCommit '<SHA of the tested commit on main>'
```

برای امضای دوباره با همان نصب‌کنندهٔ موجود در `desktop/dist`، از `-ReuseWindowsInstaller` استفاده کنید. هر چهار بسته روی سیستم ناشر امضا می‌شوند. ناشر با حساب ثبت‌شده در Git Credential Manager یا `GH_TOKEN` محلی وارد می‌شود. اسکریپت هویت حساب، مقصد عمومی و کامیت سورس را بررسی می‌کند. بسته‌ها، مانیفست و هش‌ها به انتشار پیش‌نویس می‌روند. پس از تطبیق SHA-256 همهٔ فایل‌ها، انتشار پایدار می‌شود. [مخزن انتشار](https://github.com/a-nahvi/video-converter-releases)

برنامه مانیفست آخرین نسخه را از `releases/latest/download/latest.json` می‌خواند و بسته را بر اساس سیستم و نوع نصب انتخاب می‌کند. ویندوز و AppImage امضا و شمارهٔ نسخه را پیش از نصب بررسی می‌کنند. DEB و RPM لینک فایل مناسب را برای نصب با مدیر بسته نمایش می‌دهند. [مانیفست عمومی به‌روزرسانی](https://github.com/a-nahvi/video-converter-releases/releases/latest/download/latest.json)

هر انتشار را با همان کلیدی امضا کنید که کلید عمومی آن در برنامه ثبت شده است. ویندوز کلید خصوصی را برای حساب ناشر رمز می‌کند و در `%LOCALAPPDATA%\VideoConverter.Publisher` نگه می‌دارد. اسکریپت `initialize-updater.ps1` برای راه‌اندازی اولیهٔ یک شناسهٔ انتشار تازه است. [راهنمای به‌روزرسان Tauri](https://v2.tauri.app/plugin/updater/)

نصب‌کننده برای کاربر فعلی ویندوز است. در نصب تازه، مرحلهٔ **Choose Install Location** یک پوشهٔ قابل‌نوشتن می‌خواهد. برای ارتقا، نصب‌کننده مسیر ثبت‌شدهٔ محصول را به‌کار می‌برد. به‌روزرسان داخل برنامه پس از پایان کارهای صف نصب‌کننده را اجرا می‌کند و هنگام نصب خودکار، نصب‌کننده برای بسته‌شدن فرایند برنامه صبر می‌کند. مجوز MIT قالب در `TAURI-LICENSE-MIT.txt` آمده است. [قالب رسمی NSIS در Tauri CLI 2.11.4](https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.11.4/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)

اسکریپت آماده‌سازی، آرشیو FFmpeg 9.1 برای ویندوز ۶۴ بیتی را با SHA-256 منتشرشدهٔ سازنده بررسی می‌کند. نصب‌کننده `ffmpeg.exe`، `ffprobe.exe`، مجوز GPLv3، توضیحات ساخت و نشانی کد منبع را در پوشهٔ `ffmpeg` کنار برنامه قرار می‌دهد. [انتشار Gyan.dev](https://github.com/GyanD/codexffmpeg/releases/tag/9.1)

اولین ساخت برای دریافت ابزار NSIS به اینترنت نیاز دارد. اگر WebView2 روی ویندوز مقصد موجود نباشد، نصب‌کننده هنگام اجرا آن را دریافت می‌کند.

برای ساخت توسعه از مخزن عمومی، ابتدا `prepare-development.ps1` را اجرا کنید تا آیکن‌های سیستمی لازم برای ساخت روی همان دستگاه ایجاد شوند. ساخت توسعه به کلید خصوصی انتشار نیاز ندارد. کلید خصوصی برای ساخت انتشار رسمی در `build-release.ps1` استفاده می‌شود.
