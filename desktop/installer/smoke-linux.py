"""Exercise the packaged app in a real WebKitGTK window with a generated video."""

import json
from http.client import HTTPException
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen
from zipfile import ZipFile


SERVER = "http://127.0.0.1:4444"
CASES = (
    ("hls", True),
    ("mp4", False),
    ("webm", True),
    ("hls", False),
    ("webm", False),
)


def request(method, route, data=None):
    body = json.dumps(data).encode() if data is not None else None
    req = Request(SERVER + route, body, {"Content-Type": "application/json"}, method=method)
    try:
        with urlopen(req, timeout=55) as response:
            return json.load(response)["value"]
    except HTTPError as error:
        raise RuntimeError(error.read().decode()) from error


def wait_until(test, description, seconds=30):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        if test():
            return
        time.sleep(0.2)
    raise AssertionError(f"Timed out waiting for {description}")


def ready():
    try:
        return request("GET", "/status").get("ready")
    except (URLError, RuntimeError, HTTPException):
        return False


def check_branding(session, js):
    wait_until(lambda: js("return !document.documentElement.classList.contains('text-actions')"),
               "packaged Iconly assets")

    def icon_state(selector):
        return js("const icon = document.querySelector(arguments[0] + ' .icon'); "
                  "const bounds = icon.getBoundingClientRect(); "
                  "const style = getComputedStyle(icon); "
                  "return [style.maskImage, style.opacity, style.transform, style.animationName, "
                  "bounds.x, bounds.y, bounds.width, bounds.height];", selector)

    for selector in ("#conversion-nav", "#history-nav", "#settings-nav", "#updates-nav", "#drop-zone", "#drop-choose"):
        before = icon_state(selector)
        assert "vendor/iconly/" in before[0] and before[1:4] == ["1", "none", "none"], before
        assert before[6] > 0 and before[7] > 0, before
        x, y = js("const box = document.querySelector(arguments[0]).getBoundingClientRect(); "
                  "return [Math.round(box.x + box.width/2), Math.round(box.y + box.height/2)];", selector)
        request("POST", session + "/actions", {"actions": [{
            "type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"},
            "actions": [{"type": "pointerMove", "duration": 200, "x": x, "y": y}],
        }]})
        wait_until(lambda: js("return document.querySelector(arguments[0]).matches(':hover');", selector),
                   f"Iconly hover in {selector}")
        assert icon_state(selector) == before, f"Icon moved or changed frames on hover in {selector}"
    print("Iconly glyphs are visible and keep their positions and masks on hover", flush=True)


def verify_output(folder, output, output_format, zipped, ffmpeg):
    assert output.is_file(), output
    if zipped:
        assert output.suffix == ".zip" and output.stem.isascii(), output
        with ZipFile(output) as archive:
            assert archive.testzip() is None
            if output_format != "hls":
                assert archive.namelist() == [f"{output.stem}.{output_format}"], archive.namelist()
                return
            extracted = folder / "player-fixture"
            archive.extractall(extracted)
        playlist = extracted / "playlist.m3u8"
        stem = output.stem
    elif output_format == "hls":
        assert output.name == "playlist.m3u8" and output.parent.name.isascii(), output
        assert not list(output.parent.parent.glob("*.zip"))
        playlist, stem = output, output.parent.name
    else:
        assert output.suffix == f".{output_format}" and output.stem.isascii(), output
        assert not list(output.parent.glob("*.zip"))
        return
    key = f"{stem}.key"
    assert len((playlist.parent / key).read_bytes()) == 16
    manifest = playlist.read_text(encoding="utf-8")
    assert f'METHOD=AES-128,URI="{key}"' in manifest, manifest
    assert len(list(playlist.parent.glob("segment-*.ts"))) >= 2
    subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-protocol_whitelist", "file,crypto,data",
                    "-allowed_extensions", "ALL", "-i", str(playlist), "-frames:v", "1",
                    "-f", "null", "-"], check=True, timeout=15)


def app_smoke(session, folders, ffmpeg):
    def js(script, *args):
        return request("POST", session + "/execute/sync", {"script": script, "args": list(args)})

    wait_until(lambda: js("return typeof loaded !== 'undefined' && loaded"), "the main window")
    assert js("return [document.documentElement.lang, document.documentElement.dir]") == ["fa", "rtl"]
    assert js("return [preferences.settings.format, preferences.settings.maxWidth, "
              "preferences.settings.segmentSeconds, preferences.settings.encrypt, preferences.finglish, "
              "preferences.settings.zip]") == [
        "hls", 1024, 10, True, True, True
    ]
    assert js("return !document.querySelector('#add-files') && !document.querySelector('#drop-choose').disabled")
    if os.environ.get("VC_EXPECT_BRANDING") == "1":
        check_branding(session, js)

    js("document.querySelector('#settings-nav').click();")
    assert js("return preferences.theme === 'system' && preferences.autoCheckUpdates "
              "&& !document.querySelector('#save-settings')")
    js("document.querySelector('#settings-advanced-tab').click();")
    assert js("return document.querySelector('#settings-basic').hidden "
              "&& !document.querySelector('#settings-advanced').hidden")
    js("document.querySelector('#settings-basic-tab').click(); "
       "document.querySelector('#language-trigger').click(); document.querySelector('#language-options-1').click(); "
       "document.querySelector('#theme-trigger').click(); document.querySelector('#theme-options-2').click(); "
       "document.querySelector('#auto-check-updates').click();")
    wait_until(lambda: js("return document.documentElement.dir === 'ltr' && document.documentElement.lang === 'en' "
                          "&& document.documentElement.dataset.theme === 'dark' && !preferences.autoCheckUpdates "
                          "&& !document.querySelector('#updates-auto-check').checked && !savingSettings"),
               "autosaved appearance, language and automatic update preference")
    print("Basic and Advanced settings, autosave, update preference and dark appearance passed", flush=True)
    js("document.querySelector('#conversion-nav').click();")
    js("if (window.Hls) { const trigger = Hls.prototype.trigger; "
       "Hls.prototype.trigger = function(event, data) { "
       "if (event === Hls.Events.ERROR && data.fatal) window.smokeHlsError = data.details; "
       "return trigger.call(this, event, data); }; }")

    paths = [str(video) for _, video in folders]
    js("handleDrop({payload:{type:'drop', paths:arguments[0]}});", paths)
    wait_until(lambda: js("return document.querySelectorAll('#queue-list tr').length") == len(CASES),
               "all inputs in the queue")
    assert js("const chrome = document.querySelector('.window-titlebar').getBoundingClientRect(); "
              "const nav = document.querySelector('#app-nav').getBoundingClientRect(); "
              "const queue = document.querySelector('#queue-scroll').getBoundingClientRect(); "
              "const page = document.scrollingElement; "
              "return chrome.top === 0 && nav.top === chrome.bottom && queue.top > nav.bottom "
              "&& page.scrollHeight <= page.clientHeight + 1;")

    for index, (output_format, zipped) in enumerate(CASES[1:], 1):
        js("document.querySelectorAll('#queue-list .row-output-button')[arguments[0]].click();", index)
        assert js("return document.querySelector('#rename-dialog').open")
        for field, selected in (("row-format", output_format), ("row-zip", "zip" if zipped else "direct")):
            assert js("const id = arguments[0]; const select = document.getElementById(id); "
                      "const index = [...select.options].findIndex(option => option.value === arguments[1]); "
                      "const dialog = document.querySelector('#rename-dialog'); "
                      "const header = dialog.querySelector('.dialog-heading'); "
                      "const start = header.getBoundingClientRect().top; "
                      "document.getElementById(id + '-trigger').click(); "
                      "document.getElementById(id + '-options').children[index].click(); "
                      "return header.getBoundingClientRect().top === start && dialog.scrollTop === 0;", field, selected)
        js("document.querySelector('#rename-form button[type=submit]').click();")
        wait_until(lambda: js("return editing === null"), "row output options to save")

    wait_until(lambda: js("return !document.querySelector('#start-batch').disabled"), "mixed queue previews")
    assert js("return [preferences.settings.format, preferences.settings.zip]") == ["hls", True]
    previews = js("return [...document.querySelectorAll('#queue-list tr')].map(row => "
                  "[row.querySelector('.output-name').title, row.querySelector('.output-format').textContent, "
                  "row.querySelector('.output-packaging').textContent, row.querySelector('.size-number').textContent]);")
    js("document.querySelector('#start-batch').click();")

    def converted():
        rows = js("return [...document.querySelectorAll('#queue-list tr')].map(row => "
                  "[row.dataset.status, row.querySelector('.queue-error-text').textContent]);")
        for status, error in rows:
            if status == "error":
                raise AssertionError(error)
        return all(status == "done" for status, _ in rows)

    wait_until(converted, "single batch with mixed output formats and packaging", seconds=90)
    for index, (output_format, zipped) in enumerate(CASES):
        folder, _ = folders[index]
        name, display_format, packaging, estimate = previews[index]
        output = Path(js("return document.querySelectorAll('#queue-list .output-name')[arguments[0]].title", index))
        assert output == Path(name), (name, output)
        assert display_format.lower() == output_format and packaging == ("ZIP" if zipped else "Without ZIP")
        assert estimate and estimate not in ("Unknown", "Estimating…"), estimate
        assert output.is_relative_to(folder / ("output_hls" if output_format == "hls" else "output_video"))
        verify_output(folder, output, output_format, zipped, ffmpeg)
        js("window.smokeHlsError = null; document.querySelectorAll('#queue-list .play-output')[arguments[0]].click();",
           index)

        def player_ready():
            video_state = js("const video = document.querySelector('.output-player video'); "
                             "const message = document.querySelector('.player-message'); "
                             "return [video?.readyState, message?.hidden, message?.textContent, "
                             "video?.error?.message, window.smokeHlsError];")
            if video_state[1] is False:
                raise AssertionError(f"{output_format} playback: {video_state[2:]}")
            return video_state[0] is not None and video_state[0] >= 2

        wait_until(player_ready, f"{output_format} WebKit playback")
        js("document.querySelector('.output-player video').muted = true; "
           "document.querySelector('.player-toggle').click();")
        wait_until(lambda: js("return document.querySelector('.output-player video')?.currentTime > 0.15"),
                   f"{output_format} decoded frames")
        js("document.querySelector('.output-player').close();")
        wait_until(lambda: js("return !window.isOutputPlaybackBusy()"), "playback to release its files")
        print(f"{output_format} {'ZIP' if zipped else 'direct'}: preview, conversion and WebKit playback passed",
              flush=True)

    js("document.querySelector('#history-nav').click();")
    wait_until(lambda: js("return document.querySelectorAll('#history-list .history-row').length") == len(CASES),
               "the entire mixed batch in conversion history")
    assert js("return [...document.querySelectorAll('#history-list .history-meta')].some("
              "entry => entry.textContent.includes('Without ZIP'))")


def main(application, ffmpeg):
    # An AppImage WebKit helper can still be releasing its cache after the session exits.
    with tempfile.TemporaryDirectory(prefix="video-converter-smoke-", ignore_cleanup_errors=True) as directory:
        root = Path(directory)
        original = root / "fixture.mp4"
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=25",
                        "-f", "lavfi", "-i", "sine=frequency=440", "-t", "12", "-c:v", "libx264", "-c:a", "aac",
                        "-pix_fmt", "yuv420p", str(original)], check=True, timeout=30)
        inputs = []
        for index, (output_format, zipped) in enumerate(CASES):
            folder = root / f"{index}-{output_format}-{'zip' if zipped else 'direct'}"
            folder.mkdir()
            video = folder / "جلسه اول.mp4"
            video.hardlink_to(original)
            inputs.append((folder, video))

        environment = os.environ | {
            "XDG_CONFIG_HOME": str(root / "config"),
            "XDG_DATA_HOME": str(root / "data"),
            "XDG_CACHE_HOME": str(root / "cache"),
        }
        log = root / "driver.log"
        with log.open("w") as output:
            driver = subprocess.Popen(["tauri-driver", "--native-driver", "/usr/bin/WebKitWebDriver"],
                                      env=environment, stdout=output, stderr=subprocess.STDOUT)
            session = None
            try:
                wait_until(ready, "tauri-driver to start")
                info = request("POST", "/session", {
                    "capabilities": {"alwaysMatch": {"tauri:options": {"application": application}}}
                })
                session = "/session/" + info["sessionId"]
                app_smoke(session, inputs, ffmpeg)
                preferences = json.loads((root / "config/ir.ahmad.videoconverter/preferences.json").read_text(
                    encoding="utf-8"
                ))
                assert preferences["language"] == "en" and preferences["theme"] == "dark"
                assert preferences["autoCheckUpdates"] is False
            except Exception:
                print(log.read_text(errors="replace"), file=sys.stderr)
                raise
            finally:
                if session:
                    try:
                        request("DELETE", session)
                    except (URLError, RuntimeError, HTTPException):
                        pass
                driver.terminate()
                driver.wait(timeout=10)


if __name__ == "__main__":
    main(*sys.argv[1:])
