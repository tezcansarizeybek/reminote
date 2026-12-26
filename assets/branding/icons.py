# Draws every app icon from app-icon.svg: python assets/branding/icons.py (from the repository root).
# Needs Pillow and Chrome; CHROME names another browser.
import os
import subprocess
import tempfile
from pathlib import Path
from PIL import Image, ImageDraw

root = Path(__file__).resolve().parents[2]
svg = (root / 'assets/branding/app-icon.svg').read_text('utf8')
chrome = os.environ.get('CHROME', 'C:/Program Files/Google/Chrome/Application/chrome.exe')


def draw(source, size=1024):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        page, shot = Path(tmp, 'icon.html'), Path(tmp, 'icon.png')
        page.write_text(f'<style>body{{margin:0}}svg{{display:block;width:{size}px}}</style>{source}', 'utf8')
        subprocess.run([chrome, '--headless=new', '--hide-scrollbars', '--force-device-scale-factor=1', f'--window-size={size},{size}', '--default-background-color=00000000',
                        f'--user-data-dir={tmp}/profile', f'--screenshot={shot}', page.as_uri()], check=True, capture_output=True)
        return Image.open(shot).convert('RGBA').copy()


def save(image, path, size):
    path = root / path
    image.resize((size, size), Image.LANCZOS).save(path, optimize=True)


ground = '<rect id="ground" width="1024" height="1024" rx="230" fill="url(#g)"/>'
assert ground in svg
rounded = draw(svg)
full = draw(svg.replace(' rx="230"', '')).convert('RGB')
# Android cuts its own shape out of the layer and shows its middle two thirds.
front = draw(svg.replace(ground, '').replace('<g id="mark">', '<g id="mark" transform="translate(512 512) scale(.68) translate(-515 -511)">'))
# Desktop icons keep a little air around them.
desktop = Image.new('RGBA', (1024, 1024))
desktop.alpha_composite(rounded.resize((928, 928), Image.LANCZOS), (48, 48))
circle = full.convert('RGBA')
mask = Image.new('L', (2048, 2048))
ImageDraw.Draw(mask).ellipse((0, 0, 2047, 2047), fill=255)
circle.putalpha(mask.resize((1024, 1024), Image.LANCZOS))

save(rounded, 'assets/branding/app-icon.png', 512)
save(rounded, 'web/public/icon.png', 256)
for name, size in (('icon-192', 192), ('icon-512', 512), ('icon-maskable', 512)):
    save(full, f'web/public/{name}.png', size)
for name, size in (('32x32', 32), ('icon', 32), ('tray', 32), ('128x128', 128), ('128x128@2x', 256)):
    save(rounded if size == 32 else desktop, f'rust/desktop/icons/{name}.png', size)
desktop.save(root / 'rust/desktop/icons/icon.icns')
rounded.save(root / 'rust/desktop/icons/icon.ico', sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
for density, scale in (('mdpi', 1), ('hdpi', 1.5), ('xhdpi', 2), ('xxhdpi', 3), ('xxxhdpi', 4)):
    folder = f'web/android/app/src/main/res/mipmap-{density}'
    save(rounded, f'{folder}/ic_launcher.png', int(48 * scale))
    save(circle, f'{folder}/ic_launcher_round.png', int(48 * scale))
    save(front, f'{folder}/ic_launcher_foreground.png', int(108 * scale))
