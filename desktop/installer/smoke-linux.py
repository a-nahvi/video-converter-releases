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


def app_smoke(session, folders, ffmpeg):
    def js(script, *args):
        return request("POST", session + "/execute/sync", {"script": script, "args": list(args)})

    wait_until(lambda: js("return typeof loaded !== 'undefined' && loaded"), "the main window")
    assert js("return [document.documentElement.lang, document.documentElement.dir]") == ["fa", "rtl"]
    assert js("return [preferences.settings.format, preferences.settings.maxWidth, "
              "preferences.settings.segmentSeconds, preferences.settings.encrypt, preferences.finglish]") == [
        "hls", 1024, 10, True, True
    ]

    js("document.querySelector('#settings-nav').click();")
    js("const language = document.querySelector('#language'); language.value = 'en'; "
       "language.dispatchEvent(new Event('change', {bubbles:true}));")
    wait_until(lambda: js("return document.documentElement.dir === 'ltr' && document.documentElement.lang === 'en'"),
               "English left-to-right layout")
    js("document.querySelector('#conversion-nav').click();")
    js("if (window.Hls) { const trigger = Hls.prototype.trigger; "
       "Hls.prototype.trigger = function(event, data) { "
       "if (event === Hls.Events.ERROR && data.fatal) window.smokeHlsError = data.details; "
       "return trigger.call(this, event, data); }; }")

    for output_format in ("hls", "mp4", "webm"):
        folder, video = folders[output_format]
        js("const format = document.querySelector('#format'); format.value = arguments[0]; "
           "format.dispatchEvent(new Event('change', {bubbles:true})); "
           "handleDrop({payload:{type:'drop', paths:[arguments[1]]}});", output_format, str(video))
        wait_until(lambda: js("return !document.querySelector('#start-batch').disabled"),
                   f"{output_format} size estimate")
        assert js("return document.querySelector('#queue-list .size-number').textContent.trim().length > 0")
        js("document.querySelector('#start-batch').click();")

        def converted():
            row = js("const row = document.querySelector('#queue-list tr'); "
                     "return [row?.dataset.status, row?.querySelector('.queue-error-text').textContent];")
            if row[0] == "error":
                raise AssertionError(row[1])
            return row[0] == "done"

        wait_until(converted, f"{output_format} ZIP output", seconds=55)
        output = folder / ("output_hls" if output_format == "hls" else "output_video")
        packages = list(output.glob("*.zip"))
        assert len(packages) == 1, packages
        package = packages[0]
        assert package.stem.isascii()
        with ZipFile(package) as archive:
            if output_format == "hls":
                assert archive.testzip() is None
                key = package.stem + ".key"
                assert len(archive.read(key)) == 16
                manifest = archive.read("playlist.m3u8").decode()
                assert f'METHOD=AES-128,URI="{key}"' in manifest, manifest
                assert len([name for name in archive.namelist() if name.endswith(".ts")]) >= 2
                archive.extractall(folder / "player-fixture")
                subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-protocol_whitelist", "file,crypto,data",
                                "-allowed_extensions", "ALL", "-i", str(folder / "player-fixture/playlist.m3u8"),
                                "-frames:v", "1", "-f", "null", "-"], check=True, timeout=15)
            else:
                assert archive.namelist() == [f"{package.stem}.{output_format}"], archive.namelist()

        js("window.smokeHlsError = null; document.querySelector('#queue-list .play-output').click();")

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
        js("document.querySelector('#clear-files').click();")
        wait_until(lambda: js("return !document.querySelector('#queue-list tr')"), "queue reset")
        print(f"{output_format}: encrypted playlist or video, ZIP and WebKit playback passed", flush=True)

    js("document.querySelector('#history-nav').click();")
    wait_until(lambda: js("return (document.querySelector('#history-list')?.textContent || '').includes('.mp4')"),
               "conversion history")


def main(application, ffmpeg):
    # An AppImage WebKit helper can still be releasing its cache after the session exits.
    with tempfile.TemporaryDirectory(prefix="video-converter-smoke-", ignore_cleanup_errors=True) as directory:
        root = Path(directory)
        original = root / "fixture.mp4"
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=25",
                        "-f", "lavfi", "-i", "sine=frequency=440", "-t", "12", "-c:v", "libx264", "-c:a", "aac",
                        "-pix_fmt", "yuv420p", str(original)], check=True, timeout=30)
        inputs = {}
        for output_format in ("hls", "mp4", "webm"):
            folder = root / output_format
            folder.mkdir()
            video = folder / "جلسه اول.mp4"
            video.hardlink_to(original)
            inputs[output_format] = (folder, video)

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
