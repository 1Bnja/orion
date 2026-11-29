#!/usr/bin/env python3
# Convierte el SVG de un logo al formato que lee Orion (src/logo.rs): un solo <path> blanco en un
# viewBox de 24×24, hecho solo de rectas absolutas (M, L, Z) y relleno con la regla "nonzero".
#
# Los logos que se bajan de internet traen curvas, arcos, comandos relativos, varios <path> y a
# veces la regla "evenodd". Orion no lleva una librería de SVG a propósito: los rasteriza él mismo,
# y para eso le alcanza con rectas. Este script hace el trabajo una vez, al agregar el logo:
#   - aplana curvas y arcos en tramos rectos (los bastantes para que a 28 px no se noten),
#   - orienta cada contorno según cuántos otros lo rodean (los de afuera en un sentido, los huecos
#     en el otro), así "nonzero" pinta lo mismo que pintaba "evenodd",
#   - y centra el dibujo en la caja de 24×24 con un margen, sin deformarlo.
#
# Uso:  python3 scripts/logo-svg.py ENTRADA.svg SALIDA.svg [--paths 0,2]
# --paths elige qué <path> del original conservar (por número, desde 0): sirve para dejar el
# dibujo y quitar el texto de un logo que trae el nombre al lado.
# Solo usa la biblioteca estándar.

import math
import re
import sys

VIEW = 24.0
MARGIN = 1.0
# Tramos por curva: a 28 px un logo entero ocupa 28 px, así que con esto no se ven quiebres.
CURVE_STEPS = 10


def tokens(d):
    return re.findall(r"[MmLlHhVvCcSsQqTtAaZz]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", d)


def flatten(d):
    """Los contornos de un `d` de SVG, cada uno una lista de puntos (sin repetir el primero)."""
    toks = tokens(d)
    i = 0
    shapes, cur = [], []
    x = y = 0.0
    start = (0.0, 0.0)
    last_ctrl = None
    cmd = None

    def num():
        nonlocal i
        v = float(toks[i])
        i += 1
        return v

    def flag():
        """Un flag de arco es siempre un solo dígito, 0 o 1, y puede venir pegado a lo que sigue
        ("a.5.5 0 01.5 1" es large=0, sweep=1 y x=.5): se toma el primer carácter y el resto queda
        como el próximo token."""
        nonlocal i
        t = toks[i]
        if len(t) > 1:
            toks[i] = t[1:]
        else:
            i += 1
        return float(t[0])

    def close():
        nonlocal cur
        if len(cur) >= 3:
            shapes.append(cur)
        cur = []

    while i < len(toks):
        t = toks[i]
        if re.fullmatch(r"[A-Za-z]", t):
            cmd = t
            i += 1
            if cmd in "Zz":
                close()
                x, y = start
                last_ctrl = None
                continue
        rel = cmd.islower()
        c = cmd.upper()
        ox, oy = (x, y) if rel else (0.0, 0.0)
        if c == "M":
            close()
            x, y = num() + ox, num() + oy
            start = (x, y)
            cur = [(x, y)]
            cmd = "l" if rel else "L"  # los pares que siguen a un M son líneas
            last_ctrl = None
        elif c == "L":
            x, y = num() + ox, num() + oy
            cur.append((x, y))
            last_ctrl = None
        elif c == "H":
            x = num() + (x if rel else 0.0)
            cur.append((x, y))
            last_ctrl = None
        elif c == "V":
            y = num() + (y if rel else 0.0)
            cur.append((x, y))
            last_ctrl = None
        elif c in "CS":
            if c == "C":
                x1, y1 = num() + ox, num() + oy
            else:
                x1, y1 = (2 * x - last_ctrl[0], 2 * y - last_ctrl[1]) if last_ctrl else (x, y)
            x2, y2 = num() + ox, num() + oy
            ex, ey = num() + ox, num() + oy
            for k in range(1, CURVE_STEPS + 1):
                s = k / CURVE_STEPS
                a, b, cc, dd = (1 - s) ** 3, 3 * s * (1 - s) ** 2, 3 * s * s * (1 - s), s ** 3
                cur.append((a * x + b * x1 + cc * x2 + dd * ex, a * y + b * y1 + cc * y2 + dd * ey))
            last_ctrl = (x2, y2)
            x, y = ex, ey
        elif c in "QT":
            if c == "Q":
                x1, y1 = num() + ox, num() + oy
            else:
                x1, y1 = (2 * x - last_ctrl[0], 2 * y - last_ctrl[1]) if last_ctrl else (x, y)
            ex, ey = num() + ox, num() + oy
            for k in range(1, CURVE_STEPS + 1):
                s = k / CURVE_STEPS
                a, b, cc = (1 - s) ** 2, 2 * s * (1 - s), s * s
                cur.append((a * x + b * x1 + cc * ex, a * y + b * y1 + cc * ey))
            last_ctrl = (x1, y1)
            x, y = ex, ey
        elif c == "A":
            rx, ry, rot = abs(num()), abs(num()), num()
            large, sweep = flag(), flag()
            ex, ey = num() + ox, num() + oy
            cur.extend(arc((x, y), (ex, ey), rx, ry, rot, large, sweep))
            x, y = ex, ey
            last_ctrl = None
        else:
            raise SystemExit(f"comando no soportado: {cmd}")
    close()
    return shapes


def arc(p0, p1, rx, ry, rot, large, sweep):
    """Un arco elíptico de SVG en tramos rectos (la conversión a centro de la especificación)."""
    (x1, y1), (x2, y2) = p0, p1
    if rx == 0 or ry == 0 or (x1, y1) == (x2, y2):
        return [(x2, y2)]
    phi = math.radians(rot)
    cos, sin = math.cos(phi), math.sin(phi)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    xp, yp = cos * dx + sin * dy, -sin * dx + cos * dy
    lam = (xp * xp) / (rx * rx) + (yp * yp) / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp
    den = rx * rx * yp * yp + ry * ry * xp * xp
    coef = math.sqrt(max(0.0, num / den)) * (-1 if large == sweep else 1)
    cxp, cyp = coef * rx * yp / ry, -coef * ry * xp / rx
    cx = cos * cxp - sin * cyp + (x1 + x2) / 2
    cy = sin * cxp + cos * cyp + (y1 + y2) / 2

    def angle(ux, uy, vx, vy):
        a = math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
        return a

    t1 = angle(1, 0, (xp - cxp) / rx, (yp - cyp) / ry)
    dt = angle((xp - cxp) / rx, (yp - cyp) / ry, (-xp - cxp) / rx, (-yp - cyp) / ry)
    if not sweep and dt > 0:
        dt -= 2 * math.pi
    elif sweep and dt < 0:
        dt += 2 * math.pi
    steps = max(2, int(abs(dt) / (math.pi / 2) * CURVE_STEPS))
    pts = []
    for k in range(1, steps + 1):
        t = t1 + dt * k / steps
        ex, ey = rx * math.cos(t), ry * math.sin(t)
        pts.append((cos * ex - sin * ey + cx, sin * ex + cos * ey + cy))
    return pts


def signed_area(poly):
    """Positiva si gira en el sentido de las agujas del reloj en pantalla (y hacia abajo)."""
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(poly, poly[1:] + poly[:1])) / 2


def inside(pt, poly):
    x, y = pt
    hit = False
    for (ax, ay), (bx, by) in zip(poly, poly[1:] + poly[:1]):
        if (ay > y) != (by > y) and x < ax + (y - ay) / (by - ay) * (bx - ax):
            hit = not hit
    return hit


def winding(shapes, x, y):
    turns = 0
    for pts in shapes:
        for (ax, ay), (bx, by) in zip(pts, pts[1:] + pts[:1]):
            if (ay > y) != (by > y) and x < ax + (y - ay) / (by - ay) * (bx - ax):
                turns += 1 if by > ay else -1
    return turns


def evenodd_to_nonzero(shapes):
    """Orienta cada contorno según cuántos otros lo rodean: con "nonzero" pinta lo que pintaba
    "evenodd". Un punto interior de cada contorno dice si está dentro de los demás."""
    out = []
    for i, poly in enumerate(shapes):
        probe = interior_point(poly)
        depth = sum(1 for j, other in enumerate(shapes) if j != i and inside(probe, other))
        clockwise = signed_area(poly) > 0
        want_clockwise = depth % 2 == 0
        out.append(poly if clockwise == want_clockwise else poly[::-1])
    return out


def interior_point(poly):
    """Un punto que cae dentro del contorno: el medio de un tramo, corrido apenas hacia adentro."""
    clockwise = signed_area(poly) > 0
    best = None
    for (ax, ay), (bx, by) in zip(poly, poly[1:] + poly[:1]):
        length = math.hypot(bx - ax, by - ay)
        if length == 0:
            continue
        # Hacia adentro: a la derecha del tramo si gira como el reloj (y hacia abajo).
        nx, ny = (-(by - ay) / length, (bx - ax) / length)
        if clockwise:
            nx, ny = -nx, -ny
        eps = min(length * 0.01, 1e-3 * max(1.0, length))
        p = ((ax + bx) / 2 + nx * eps, (ay + by) / 2 + ny * eps)
        if inside(p, poly):
            return p
        best = best or p
    return best or poly[0]


def fit(shapes):
    """Escala y centra el dibujo en la caja de 24×24, con `MARGIN` alrededor y sin deformarlo."""
    xs = [x for s in shapes for x, _ in s]
    ys = [y for s in shapes for _, y in s]
    w, h = max(xs) - min(xs), max(ys) - min(ys)
    scale = (VIEW - 2 * MARGIN) / max(w, h)
    ox = (VIEW - w * scale) / 2 - min(xs) * scale
    oy = (VIEW - h * scale) / 2 - min(ys) * scale
    return [[(x * scale + ox, y * scale + oy) for x, y in s] for s in shapes]


def simplify(poly, tolerance=0.02):
    """Quita los puntos que casi no cambian la forma (tramos casi rectos de una curva)."""
    out = [poly[0]]
    for p in poly[1:]:
        if math.hypot(p[0] - out[-1][0], p[1] - out[-1][1]) > tolerance:
            out.append(p)
    return out if len(out) >= 3 else poly


def paths(svg):
    """Cada <path> del SVG: su `d` y su regla de relleno (la suya o la del <svg>)."""
    root = re.search(r"<svg\b[^>]*>", svg).group(0)
    default = "evenodd" if 'fill-rule="evenodd"' in root else "nonzero"
    found = []
    for tag in re.findall(r"<path\b[^>]*>", svg):
        d = re.search(r'\sd="([^"]*)"', tag).group(1)
        rule = re.search(r'fill-rule="(\w+)"', tag)
        found.append((d, rule.group(1) if rule else default))
    return found


def convert(svg, keep=None):
    shapes = []
    for n, (d, rule) in enumerate(paths(svg)):
        if keep is not None and n not in keep:
            continue
        flat = flatten(d)
        # "nonzero" con contornos propios: igual se normaliza, para que sumado a los otros
        # <path> no se cancelen al superponerse (cada <path> se pinta por separado en SVG).
        shapes.extend(evenodd_to_nonzero(flat) if rule == "evenodd" else flat)
    return [simplify(s) for s in fit(shapes)]


def coverage(shapes, side, rule="nonzero"):
    """Lo que pinta cada píxel (0/1, con el centro del píxel), para comparar original y copia."""
    step = VIEW / side
    out = []
    for r in range(side):
        for c in range(side):
            w = winding(shapes, (c + 0.5) * step, (r + 0.5) * step)
            out.append(int(w % 2 != 0 if rule == "evenodd" else w != 0))
    return out


def fmt(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def write(shapes, out):
    d = " ".join(
        "M " + " ".join(("L " if k else "") + f"{fmt(x)} {fmt(y)}" for k, (x, y) in enumerate(s)) + " Z"
        for s in shapes
    )
    with open(out, "w") as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#fff" d="{d}"/></svg>\n')


def main():
    args = sys.argv[1:]
    keep = None
    if "--paths" in args:
        i = args.index("--paths")
        keep = {int(n) for n in args[i + 1].split(",")}
        del args[i : i + 2]
    src, dst = args
    with open(src) as f:
        svg = f.read()
    shapes = convert(svg, keep)
    write(shapes, dst)
    print(f"{dst}: {len(shapes)} contornos, {sum(len(s) for s in shapes)} puntos")


if __name__ == "__main__":
    main()
