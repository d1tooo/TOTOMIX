from PIL import Image, ImageDraw
GOLD, BG = (0xD4, 0xAF, 0x37, 255), (0x0B, 0x0B, 0x0D, 255)
# crossbar, stem, two waveform bars (32-unit grid)
BARS = [(5, 6, 27, 10), (14, 10, 18, 27), (7, 13, 11, 20), (21, 13, 25, 20)]

def icon(n):
    k = 8
    bg = Image.new("RGBA", (n * k, n * k))
    ImageDraw.Draw(bg).rounded_rectangle((0, 0, n * k - 1, n * k - 1), radius=n * k * 7 // 32, fill=BG)
    img = bg.resize((n, n), Image.LANCZOS)
    d = ImageDraw.Draw(img)
    for x0, y0, x1, y1 in BARS:  # snapped to whole pixels so small sizes stay sharp
        d.rectangle((round(x0 * n / 32), round(y0 * n / 32), round(x1 * n / 32) - 1, round(y1 * n / 32) - 1), fill=GOLD)
    return img

sizes = [256, 64, 48, 32, 24, 16]
imgs = [icon(n) for n in sizes]
imgs[0].save("assets/totomix.ico", sizes=[(n, n) for n in sizes], append_images=imgs[1:])
icon(1024).save("assets/totomix.png")
open("assets/window64.rgba", "wb").write(icon(64).tobytes())
rects = "".join(f'<rect x="{a}" y="{b}" width="{c-a}" height="{d-b}" fill="#D4AF37"/>' for a, b, c, d in BARS)
open("assets/totomix.svg", "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0B0B0D"/>{rects}</svg>')
