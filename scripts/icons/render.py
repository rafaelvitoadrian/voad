"""Build VOAD's native icon atlases from meshes in Blender, with no external artwork."""

from pathlib import Path
import math as m
import sys
import bpy
from mathutils import Vector

ROOT = Path(__file__).resolve().parent
OUT = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
MODELS = [
    s.split() for s in (ROOT / "models.tsv").read_text().splitlines() if s and not s.startswith("#")
]
COLS = 13
ROWS = m.ceil(len(MODELS) / COLS)
# Stage in 24-unit design cells, front faces along positive Z.
PAL = dict(
    blue=("2467ca", "7bb8ff"),
    teal=("008362", "49d9ac"),
    red=("d53050", "ff818a"),
    orange=("c57407", "ffb24f"),
    purple=("7254c9", "bda0ff"),
    slate=("3c5473", "b8c7de"),
    ink=("14315c", "192f51"),
    white=("f6fbff", "112945"),
    ice=("b4dcff", "335a8a"),
    sky=("64b7ff", "c8e7ff"),
    paper=("ffffff", "ffffff"),
    rim=("ffffff", "142440"),
    deep=("092451", "092451"),
    marine=("0945a7", "0945a7"),
    azure=("2482ed", "2482ed"),
    aqua=("4fe9df", "4fe9df"),
)
TAU = m.tau


def linear(hexcode):
    return tuple(((int(hexcode[i : i + 2], 16) / 255 + 0.055) / 1.055) ** 2.4 for i in (0, 2, 4)) + (1,)


def setup(w, h, pixels, samples):
    global scene, materials
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = False
    scene.cycles.max_bounces = 1
    scene.cycles.diffuse_bounces = 1
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.seed = 11
    scene.view_settings.view_transform = "Standard"
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.resolution_percentage = 100
    scene.render.resolution_x = w * pixels
    scene.render.resolution_y = h * pixels
    scene.render.filter_size = 1.1
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.color = (0.55, 0.62, 0.76)
    cam = bpy.data.cameras.new("Orthographic")
    cam.type = "ORTHO"
    cam.ortho_scale = 24 * max(w, h)
    scene.camera = obj("Front", cam)
    scene.camera.location = (12 * w, -12 * h, 60)
    for name, direction, strength in [("Key", (-0.5, 0.7, 1), 2.1), ("Edge", (0.9, -0.3, 0.7), 0.65)]:
        sun = bpy.data.lights.new(name, "SUN")
        sun.energy = strength
        sun.angle = 0.22
        light = obj(name, sun)
        light.rotation_euler = Vector(direction).to_track_quat("Z", "Y").to_euler()
    materials = {}
    for name in PAL:
        mat = bpy.data.materials.new(name)
        mat.use_nodes = True
        shader = mat.node_tree.nodes.get("Principled BSDF")
        shader.inputs["Roughness"].default_value = 0.48
        shader.inputs["Specular IOR Level"].default_value = 0.14
        materials[name] = shader


def obj(name, data):
    o = bpy.data.objects.new(name, data)
    scene.collection.objects.link(o)
    return o


def render(name, tone):
    for key, shader in materials.items():
        shader.inputs["Base Color"].default_value = linear(PAL[key][tone])
    scene.render.filepath = str(OUT / (name + ".png"))
    bpy.ops.render.render(write_still=True)


def put(data, k):
    o = obj(label, data)
    o.location = (ox, -oy, (len(scene.collection.objects) % 97) * 0.0007)
    data.materials.append(bpy.data.materials[k])
    return o


def poly(points, k, z=0, bevel=0.22):
    # Convex and concave closed profiles with a real chamfered sidewall.
    p = list(points)
    if sum(x * y2 - y * x2 for (x, y), (x2, y2) in zip(p, p[1:] + p[:1])) > 0:
        p.reverse()
    n = len(p)
    mesh = bpy.data.meshes.new(label)
    faces = [tuple(reversed(range(n))), tuple(range(n, 2 * n))]
    for i in range(n):
        j = (i + 1) % n
        faces.append((i, j, j + n, i + n))
    mesh.from_pydata([(x, -y, h) for h in [z - max(0.58, 2.2 * bevel), z] for x, y in p], [], faces)
    mesh.update()
    o = put(mesh, k)
    mod = o.modifiers.new("Soft edge", "BEVEL")
    mod.width = bevel
    mod.segments = 3
    mod.use_clamp_overlap = False
    mod.limit_method = "ANGLE"
    mod.angle_limit = 0.6
    mod.harden_normals = True


def arc(x, y, r, a=0, b=360, ry=None, n=32):
    return [
        (x + r * m.cos(t), y + (ry or r) * m.sin(t))
        for t in (m.radians(a + (b - a) * i / n) for i in range(n + 1))
    ]


def rect(x, y, w, h, k, z=0, r=1.1, bevel=0.19):
    r = min(r, w * 0.48, h * 0.48)
    pts = []
    for i, (a, b) in enumerate(
        [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)]
    ):
        pts.extend(arc(a, b, r, 90 * i - 90, 90 * i, n=6))
    poly(pts, k, z, min(bevel, r * 0.7))


def dot(x, y, r, k, z=0, ry=None):
    poly(arc(x, y, r, ry=ry)[:-1], k, z, min(0.18, r * 0.33, (ry or r) * 0.32))


def line(p, k, z=0.6, w=2):
    # Round joins at turns and round terminals keep strokes clear at 16 px.
    path = bpy.data.curves.new(label, "CURVE")
    path.dimensions = "3D"
    path.bevel_depth = w / 2
    path.bevel_resolution = 3
    path.use_fill_caps = True
    spline = path.splines.new("POLY")
    spline.points.add(len(p) - 1)
    for pt, (x, y) in zip(spline.points, p):
        pt.co = (x, -y, z - w / 2, 1)
    put(path, k)
    for x, y in [p[0], p[-1]] if len(p) > 12 else p:
        dot(x, y, w / 2, k, z)


def arrow(a, b, k, z=0.8, w=2.45, head=4):
    x, y = b
    d = (Vector(a) - Vector(b)).normalized()
    end = Vector(b) + d * head
    off = Vector((-d.y, d.x)) * head
    line([a, b], k, z, w)
    line([end + off, b, end - off], k, z, w)


def plus(x, y, r, k, z=0.8):
    rect(x - r, y - 1.45, r * 2, 2.9, k, z)
    rect(x - 1.45, y - r, 2.9, r * 2, k, z + 0.04)


def ribbon():
    # Folded V, a light left stroke over an azure return and a floating data bar.
    rect(1.1, 1.1, 21.8, 21.8, "deep", 0, 5.25, 0.66)
    rect(1.42, 1.40, 21.16, 21.05, "marine", 0.32, 5.02, 0.26)
    # Let the light roll off across the enamel base of the desktop mark.
    nodes = bpy.data.materials["marine"].node_tree
    coord = nodes.nodes.new("ShaderNodeTexCoord")
    axis = nodes.nodes.new("ShaderNodeSeparateXYZ")
    ramp = nodes.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color = linear("112e76")
    ramp.color_ramp.elements[1].color = linear("1165ce")
    nodes.links.new(coord.outputs["Generated"], axis.inputs[0])
    nodes.links.new(axis.outputs["Y"], ramp.inputs["Fac"])
    nodes.links.new(ramp.outputs["Color"], materials["marine"].inputs["Base Color"])
    poly([(3.6, 6), (8.1, 6), (14.1, 19), (9.95, 19)], "paper", 1.26, 0.18)
    poly([(15.94, 6), (20.42, 6), (14.08, 19), (11.98, 14.42)], "aqua", 1.34, 0.19)
    poly([(9.54, 6), (14.48, 6), (13.06, 9.19), (10.96, 9.19)], "sky", 1.18, 0.15)


def mark(b):
    # Separate the operation from the subject with a narrow knockout.
    x = y = 17.6
    bg = {
        "plus": "teal",
        "in": "teal",
        "play": "teal",
        "check": "teal",
        "refresh": "teal",
        "minus": "red",
        "stop": "red",
        "cross": "red",
        "undo": "orange",
        "pen": "orange",
        "gear": "slate",
        "bolt": "orange",
        "db": "purple",
        "clock": "purple",
        "key": "orange",
    }.get(b, "blue")
    dot(x, y, 6.22, "rim", 1.56)
    dot(x, y, 5.32, bg, 1.92)
    k = "white"

    def l(p, w=1.55):
        line([(x + i, y + j) for i, j in p], k, 2.4, w)

    if b == "plus":
        l([(-2.7, 0), (2.7, 0)])
        l([(0, -2.7), (0, 2.7)])
    elif b == "minus":
        l([(-2.7, 0), (2.7, 0)])
    elif b == "cross":
        l([(-2, -2), (2, 2)])
        l([(2, -2), (-2, 2)])
    elif b == "check":
        l([(-2.9, 0), (-0.75, 2.1), (2.9, -2)])
    elif b == "pen":
        l([(-2, 2), (2, -2)], 2.35)
    elif b == "stop":
        rect(x - 2.25, y - 2.25, 4.5, 4.5, k, 2.4, 0.55)
    elif b == "play":
        poly([(16, 14.65), (20.8, 17.6), (16, 20.55)], k, 2.4, 0.1)
    elif b in ("search", "key"):
        line(arc(x - 1, y - 1, 1.95, n=24), k, 2.4, 1.35)
        l([(0.4, 0.4), (2.65, 2.65)])
        if b == "key":
            l([(1.2, 1.2), (2.6, 0)])
    elif b in ("in", "out", "up"):
        a = (x, y - 2.85)
        d = (x, y + 2.85)
        if b == "out":
            a = (x + 2.1, y - 2.1)
            d = (x - 2.1, y + 2.1)
        arrow(a, d, k, 2.4, 1.6, 2.45) if b == "in" else arrow(d, a, k, 2.4, 1.6, 2.45)
    elif b == "refresh":
        line(arc(x, y, 2.65, -10, 278), k, 2.4, 1.35)
        l([(0, -3.5), (1.35, -2.65), (0.2, -1.5)], 1.1)
    elif b == "info":
        dot(x, y - 2, 0.8, k, 2.4)
        l([(0, 0), (0, 2.5)])
    elif b == "undo":
        l([(2.6, 2), (2.6, -0.6), (-2.65, -0.6)])
        l([(-0.65, -2.65), (-2.65, -0.6), (-0.65, 1.45)])
    elif b == "pulse":
        l([(-3.3, 0), (-1.8, 0), (-1, -2.15), (0.65, 2.2), (1.7, 0), (3.25, 0)], 1.25)
    elif b == "grid":
        for i in (-1.5, 1.5):
            for j in (-1.5, 1.5):
                rect(x + i - 1, y + j - 1, 2, 2, k, 2.4, 0.35)
    elif b == "bars":
        for i in (-1, 0, 1):
            l([(i * 2.4, 2.3), (i * 2.4, -1.3 - i * 1.45)], 1.4)
    elif b in ("gear", "clock"):
        line(arc(x, y, 2.65, n=24), k, 2.4, 1.25)
        if b == "gear":
            for i in range(6):
                dot(x + 3 * m.cos(i * TAU / 6), y + 3 * m.sin(i * TAU / 6), 0.74, k, 2.4)
        else:
            l([(0, -1.5), (0, 0), (1, 0)], 0.9)
    elif b == "code":
        for d in (-1, 1):
            l([(d * 1.35, -2), (d * 3, 0), (d * 1.35, 2)], 1.15)
    elif b == "tree":
        l([(0, -2.75), (0, 0)])
        l([(-2, 2), (-2, 0), (2, 0), (2, 2)])
    elif b == "db":
        for i in (-1.8, 0, 1.8):
            dot(x, y + i, 2.9, k, 2.4, 0.68)
    elif b == "cube":
        poly([(x + m.cos(i * TAU / 6) * 3, y + m.sin(i * TAU / 6) * 3) for i in range(6)], k, 2.4)
    elif b == "eye":
        dot(x, y, 3.55, k, 2.4, 2.3)
        dot(x, y, 1.3, bg, 2.7)
    elif b == "bolt":
        poly(
            [(18, 14), (14.7, 18.3), (17.5, 18.3), (16.9, 21), (20.4, 16.6), (17.7, 16.6)], k, 2.4, 0.08
        )
    elif b == "compare":
        arrow((15, 16), (20, 16), k, 2.4, 1.1, 1.3)
        arrow((20, 19), (15, 19), k, 2.4, 1.1, 1.3)
    elif b == "save":
        rect(14.7, 14.7, 5.8, 5.8, k, 2.4, 0.5)
        rect(16, 17.7, 3, 2.8, bg, 2.65, 0.35)
    else:
        raise ValueError(b)


def desktop():
    global ox, oy, label
    setup(1, 1, 768, 18)
    ox = oy = 0
    label = "VOAD"
    ribbon()
    render("voad", 0)


def body(shape, k):
    w = "white"
    if shape in ("db", "disks"):
        n = 3 if shape == "db" else 2
        for i in reversed(range(n)):
            y = 5.25 + i * (6 if n == 3 else 10)
            rect(2.7, y, 18.6, 3.8, k, 0, 1.6)
            dot(12, y + 3, 9.3, k, 0.08, 3.5)
            dot(12, y + 1.25, 9.3, w, 0.32, 3.65)
            dot(12, y, 9.3, k, 0.56, 3.55)
            if i == 0:
                dot(12, y, 6.8, "sky", 0.8, 1.7)
            if n == 2:
                dot(6.2, y + 4.24, 0.9, w, 0.87)
    elif shape in ("grid", "calendar", "columns", "tiles"):
        rect(1.9, 3, 20.2, 18.5, k, 0, 2.7)
        cols = 3 if shape == "columns" else 2
        rows = 1 if shape == "columns" else 2
        sx = 4.1
        sy = 5.3 if shape in ("tiles", "columns") else 8.3
        for i in range(cols):
            for j in range(rows):
                dx = (18 - sx + 3.85) / cols
                dy = (21.25 - sy) / rows
                rect(
                    sx + dx * i,
                    sy + dy * j,
                    dx - 2,
                    dy - 2,
                    w if shape != "tiles" or i != j else "sky",
                    0.44,
                    0.55,
                )
        if shape == "calendar":
            for x in [7, 17]:
                rect(x - 1.2, 1, 2.4, 5, "slate", 0.45)
    elif shape in ("page", "list", "align", "indent", "unindent"):
        if shape == "page":
            poly([(4, 2), (14, 2), (20, 8), (20, 22), (4, 22)], k, 0, 0.42)
            poly([(14, 2.5), (14, 8), (19.5, 8)], "ice", 0.43)
            for i, d in enumerate([5, 10, 7]):
                rect(6.5, 8.3 + i * 4, d, 1.9, w, 0.52, 0.6)
        elif shape == "list":
            for j in [4, 11, 18]:
                rect(2, j - 1, 4, 4, k, 0, 0.95)
                rect(8, j, 14, 2.3, k, 0)
        else:
            for i in range(4):
                x = 3 if i in [0, 3] else 10
                rect(x, 2.7 + i * 5.28, 21.8 - x, 2.6, k, 0)
            if shape == "align":
                rect(2, 8, 4.5, 2.6, "teal")
                rect(2, 13.3, 4.5, 2.6, "teal")
            else:
                poly(
                    [(2, 8), (8, 12), (2, 16)] if shape == "indent" else [(8, 8), (2, 12), (8, 16)],
                    "teal",
                )
    elif shape in ("user", "people"):
        if shape == "people":
            dot(17, 7.2, 3.9, "blue")
            rect(11, 12.5, 11.7, 8, "blue", 0, 3)
        x = 9 if shape == "people" else 12
        dot(x, 6.6, 4.9, k, 0.67)
        rect(x - 7.8, 13.1, 15.6, 8.5, k, 0.65, 4)
    elif shape == "group":
        for x, y in [(3, 3), (3, 13), (13, 13)]:
            rect(x, y, 8, 8, k, 0, 2.6)
        dot(17, 7, 4, "teal")
    elif shape == "search":
        line(arc(9.5, 9.5, 6.7), k, 0.58, 3.2)
        line([(14.5, 14.5), (20.6, 20.6)], k, 0.65, 3.65)
    elif shape in ("pulse", "heart"):
        if shape == "heart":
            poly(
                [
                    (12, 21.6),
                    (3, 13),
                    (1.6, 9),
                    (2.6, 5.6),
                    (5, 3.45),
                    (8, 3.1),
                    (12, 5.3),
                    (16, 3.1),
                    (19, 3.45),
                    (21.4, 5.6),
                    (22.4, 9),
                    (21, 13),
                ],
                k,
                0,
                0.52,
            )
        line(
            [(2.1, 12), (6.8, 12), (9.6, 5.8), (13.2, 17.5), (16.6, 10.3), (18, 12), (21.9, 12)],
            w if shape == "heart" else k,
            0.8,
            2.0 if shape == "heart" else 2.65,
        )
    elif shape == "plug":
        for x in (8, 16):
            rect(x - 1.45, 1.4, 2.9, 7.5, k)
        rect(8.9, 15.4, 6.2, 7, k, -0.2)
        rect(4, 7.7, 16, 10.3, k, 0.35, 4)
        rect(2.3, 7.3, 19.4, 3.25, k, 0.75)
        rect(7.2, 11.7, 9.5, 1.8, w, 0.82)
    elif shape == "gear":
        poly(
            [
                (12 + r * m.cos(a), 12 + r * m.sin(a))
                for i in range(8)
                for j, r in [(-0.46, 8.1), (-0.28, 8.1), (-0.23, 10.7), (0.23, 10.7), (0.28, 8.1)]
                for a in [(i + j) * TAU / 8]
            ],
            k,
            0,
            0.35,
        )
        dot(12, 12, 4.5, w, 0.48)
    elif shape in ("tree", "graph", "plan", "branch"):
        if shape == "branch":
            line([(6, 5), (6, 20)], k, 0.34, 2.9)
            line([(6, 16), (17.8, 12), (17.8, 5)], k, 0.34, 2.9)
            nodes = [(6, 5), (6, 19), (17.8, 5)]
        elif shape == "graph":
            line([(5, 6), (19, 6), (19, 18), (5, 18), (5, 6)], k, 0.34, 2.55)
            nodes = [(5, 6), (19, 6), (19, 18), (5, 18)]
        elif shape == "plan":
            line([(5, 4), (5, 18.7), (14, 18.7)], k, 0.34, 2.5)
            line([(5, 11), (14, 11)], k, 0.34, 2.5)
            nodes = [(5, 4), (17, 11), (17, 19)]
        else:
            line([(5, 18), (5, 11), (19, 11), (19, 18)], k, 0.34, 2.65)
            line([(12, 5), (12, 11)], k, 0.34, 2.65)
            nodes = [(12, 5), (5, 18), (19, 18)]
        for i, (x, y) in enumerate(nodes):
            hue = "teal" if i == 1 else k
            if shape == "branch":
                dot(x, y, 3.55, hue, 0.75)
            else:
                rect(x - 3.95, y - 3.13, 7.9, 6.26, hue, 0.72, 1.5)
    elif shape == "shield":
        poly([(12, 1.35), (21, 5), (20, 14), (17, 18.7), (12, 22.5), (7, 18.7), (4, 14), (3, 5)], k)
        line([(7, 11), (10.4, 14), (16.8, 7.6)], w, 0.75, 2.35)
    elif shape in ("window", "monitor", "terminal"):
        h = 15 if shape == "monitor" else 18
        rect(1.6, 3, 20.8, h, k, 0, 2.7)
        if shape == "terminal":
            line([(5.4, 7.6), (10, 12), (5.4, 16.4)], w, 0.6, 2.2)
            rect(12, 15, 6.5, 2, w, 0.64)
        else:
            rect(
                4,
                5.4 if shape == "monitor" else 8,
                16,
                h - (4.8 if shape == "monitor" else 7.35),
                w,
                0.5,
            )
            if shape == "monitor":
                rect(10, 17, 4, 4, k)
                rect(6.3, 20, 11.4, 2.2, k)
            else:
                rect(8.65, 7, 2.4, 12.4, k, 0.8)
    elif shape in ("code", "compare", "function"):
        if shape == "compare":
            arrow((3, 7), (21, 7), k, 0.6, 2.9, 4.5)
            arrow((21, 17), (3, 17), "teal" if k == "blue" else "blue", 0.6, 2.9, 4.5)
        elif shape == "code":
            for d in (-1, 1):
                line([(12 + d * 5, 6), (12 + d * 9.8, 12), (12 + d * 5, 18)], k, 0.77, 2.75)
            line([(10, 20.5), (14, 3.5)], k, 0.77, 2.6)
        else:
            line([(4, 21), (7, 21), (11, 3), (16, 3)], k, 0.7, 2.8)
            line([(5, 10), (14, 10)], k, 0.7, 2.45)
            line([(14, 14), (21, 21)], k, 0.7, 2.5)
            line([(21, 14), (14, 21)], k, 0.7, 2.5)
    elif shape in ("copy", "stack", "disk"):
        if shape == "copy":
            rect(2.1, 1.6, 14.9, 16.65, k, 0, 2.6)
            rect(6.6, 6.4, 15, 16, k, 0.6, 2.6)
            rect(9, 8.8, 10.1, 11.2, w, 0.94)
            rect(5, 4.5, 9, 1.9, w, 0.53)
        else:
            if shape == "stack":
                rect(1.3, 1.3, 16, 16, "slate", -0.29, 2.25)
            a = 5 if shape == "stack" else 2.55
            poly([(a, a), (17.9, a), (21.7, a + 4), (21.7, 21.7), (a, 21.7)], k, 0.3, 0.35)
            rect(a + 3, a, 9, 6.2, w, 0.8, 0.55)
            rect(a + 2.92, a + 1, 3.1, 4.15, k, 1, 0.45)
            rect(a + 3, 13.4, 18 - a, 8, w, 0.81, 0.85)
            rect(a + 5, 16, 12 - a, 2, k, 1.05, 0.68)
    elif shape == "folder":
        poly([(1.7, 4), (9, 4), (11.7, 6.8), (21, 6.8), (21, 20), (1.7, 20)], k, 0, 0.48)
        poly([(1.7, 20), (4.2, 9), (22.95, 9), (20.5, 20)], k, 0.67, 0.49)
    elif shape in ("rotate", "clock", "cancel", "stop", "play"):
        if shape == "rotate":
            line(arc(12, 12, 8, -20, 263), k, 0.72, 3.2)
            poly([(10, 1), (17.2, 4.1), (10, 9.3)], k, 0.9, 0.23)
        elif shape == "play":
            poly([(5, 2), (22, 12), (5, 22)], k, 0, 0.69)
        elif shape == "stop":
            rect(2.9, 2.9, 18.2, 18.2, k, 0, 3.8, 0.58)
        elif shape == "cancel":
            line(arc(12, 12, 9), k, 0.77, 2.9)
            line([(5.5, 5.5), (18.5, 18.5)], k, 0.76, 2.9)
        else:
            line(arc(12, 12, 9.1), k, 0.7, 2.6)
            line([(12, 6), (12, 12), (16, 14)], k, 0.7, 2.55)
    elif shape == "speech":
        rect(1.7, 2.8, 20.6, 15.8, k, 0, 4)
        poly([(5, 16), (5, 22.1), (12, 16)], k, 0.06)
        for x in (6.8, 12, 17.2):
            dot(x, 10.65, 1.5, w, 0.7)
    elif shape == "filter":
        poly([(1.4, 3), (22.6, 3), (14.2, 13), (14.2, 19), (9.5, 22), (9.5, 13)], k, 0, 0.35)
    elif shape == "pencil":
        poly([(2, 22), (3.9, 15), (17, 1.9), (22, 7), (9, 20)], k, 0, 0.32)
        line([(14, 6), (18.4, 10.4)], w, 0.65, 2.1)
    elif shape == "trash":
        poly([(4.4, 7.8), (19.6, 7.8), (18.2, 22), (5.8, 22)], k, 0, 0.36)
        rect(2, 3.6, 20, 2.8, k)
        rect(8, 1.2, 8, 3, k)
        for x in [8.8, 13.5]:
            rect(x, 10, 1.9, 9, w, 0.54)
    elif shape == "plus":
        plus(12, 12, 9, k)
    elif shape == "bars":
        for i in range(3):
            rect(2 + i * 7.1, 13.4 - i * 5.6, 5.4, 8.2 + i * 5.6, k, 0, 1.55)
    elif shape == "cube":
        poly([(12, 1), (21.3, 6), (12, 11.4), (2.7, 6)], "sky")
        poly([(1.9, 7.55), (11.1, 12.7), (11.1, 23), (1.9, 17.7)], k)
        poly([(22.1, 7.55), (13, 12.7), (13, 23), (22.1, 17.7)], "slate")
    elif shape in ("arrow", "back", "up"):
        a, b = {"back": ((21, 12), (3.2, 12)), "arrow": ((3, 12), (21, 12)), "up": ((12, 21), (12, 3))}[
            shape
        ]
        arrow(a, b, k, 0.67, 3, 7)
    elif shape == "key":
        line(arc(8, 8, 5.5), k, 0.74, 3)
        line([(12.3, 12.3), (20, 20)], k, 0.74, 3.15)
        line([(15, 15), (18, 12)], k, 0.74, 3)
    elif shape in ("expand", "collapse"):
        rect(2, 2, 20, 20, k, 0, 3.8)
        rect(5, 10.5, 14, 3, w, 0.65)
        if shape == "expand":
            rect(10.5, 5, 3, 14, w, 0.68)
    elif shape == "flask":
        poly([(8, 3), (16, 3), (16, 10), (22, 21), (2, 21), (8, 10)], k)
        rect(6, 1.8, 12, 2.7, k, 0.4)
        poly([(10.5, 5), (13.5, 5), (13.5, 11), (15.5, 14.1), (8.5, 14.1), (10.5, 11)], w, 0.63)
    else:
        extra(shape, k)


def extra(s, k):
    w = "white"
    if s == "rocket":
        poly([(4.8, 13.8), (8.2, 7.3), (15, 2.8), (22.3, 1.6), (21, 9), (16.8, 15.8), (10, 19.6)], k)
        poly([(3, 12), (1.6, 7.5), (8.4, 6.7)], k)
        poly([(12, 20.6), (16, 17), (15, 22)], k)
        dot(15.6, 8.2, 2.8, w, 0.7)
        line([(3, 21), (6, 18)], "orange", 0.8, 3.5)
    elif s == "chip":
        rect(4, 4, 16, 16, k, 0, 2.3)
        for j in [6.55, 12, 17.45]:
            for a in [1, 19]:
                rect(a, j - 1.25, 4, 2.5, k)
                rect(j - 1.25, a, 2.5, 4, k)
        rect(8, 8, 8, 8, w, 0.5, 1.2)
    elif s == "link":
        for x, y in [(15, 9), (9, 15)]:
            line(arc(x, y, 5.9), k, 0.62, 3.3)
    elif s == "radio":
        dot(12, 12, 2.65, k, 0.4)
        for angle in (0, 180):
            for r in (6.1, 10):
                line(arc(12, 12, r, angle - 44, angle + 44), k, 0.7, 2.25)
    elif s == "globe":
        line(arc(12, 12, 9.35), k, 0.51, 2.4)
        line(arc(12, 12, 4, ry=9), k, 0.5, 2)
        line([(3.6, 12), (20.4, 12)], k, 0.51, 2)
    elif s == "pin":
        poly([(7, 1.6), (17, 1.6), (16, 10), (20, 15), (4, 15), (8, 10)], k)
        rect(5.5, 1.65, 13, 2.75, k, 0.24)
        poly([(10.55, 14.6), (13.45, 14.6), (12, 23.2)], "slate", -0.3, 0.15)
    elif s == "compass":
        line(arc(12, 12, 9.25), k, 0.8, 2.65)
        poly([(17, 6.4), (14.2, 14.3), (7, 17.6), (9.6, 9.7)], k)
    elif s == "bell":
        rect(5, 4, 14, 14, k, 0, 6)
        dot(12, 3.7, 2.6, k)
        poly([(5, 9), (19, 9), (20, 14), (22, 18.2), (2, 18.2), (4, 14)], k, 0.1)
        dot(12, 20.7, 3.2, k, 0, 1.7)
    elif s == "cloud":
        dot(11, 10, 7, k)
        dot(6.6, 13.9, 5.15, k)
        dot(17, 13.45, 5.6, k)
        rect(6, 11, 11, 8, k)
    elif s == "bulb":
        dot(12, 9, 8, k)
        rect(7.8, 13, 8.4, 5.1, k, 0.2)
        rect(8.4, 19.55, 7.2, 3, "slate")
        line([(9, 9), (12, 12), (15, 9)], w, 0.8, 2.1)
    elif s == "camera":
        rect(2, 6, 20, 14, k, 0, 2.75)
        rect(6, 3, 10, 5, k)
        dot(11.8, 12.6, 5.3, w, 0.6)
        dot(11.8, 12.6, 3.1, k, 0.94)
    elif s == "sort":
        arrow((6, 20), (6, 4), k, 0.6, 2.75, 4.1)
        arrow((18, 4), (18, 20), k, 0.6, 2.75, 4.1)
    elif s == "ruler":
        poly([(1, 16), (16, 1), (23, 8), (8, 23)], k)
        for i in range(4):
            line([(4 + i * 3.3, 13 - i * 3.3), (7 + i * 3.3, 16 - i * 3.3)], w, 0.6, 1.45)
    elif s == "index":
        for i in range(3):
            rect(2, 2 + i * 7, 5, 5, k, 0, 1.7)
            rect(9.4, 3 + i * 7, 12.4, 3, k)
    elif s == "shrink":
        line([(2.5, 2.5), (10, 10)], k, 0.54, 2.6)
        line([(3.4, 10), (10, 10), (10, 3.4)], k, 0.54, 2.6)
        line([(21.5, 21.5), (14, 14)], k, 0.54, 2.6)
        line([(20.6, 14), (14, 14), (14, 20.6)], k, 0.54, 2.6)
    elif s in ("eye", "eyeOff"):
        line(arc(12, 12, 10, ry=6.75), k, 0.6, 2.15)
        dot(12, 12, 3.7, k)
        if s == "eyeOff":
            line([(3, 3), (21, 21)], k, 0.87, 2.55)
    elif s == "star":
        poly(
            [
                (12 + r * m.sin(i * TAU / 10), 12 - r * m.cos(i * TAU / 10))
                for i in range(10)
                for r in [10.9 if not i % 2 else 5.9]
            ],
            k,
        )
    elif s == "sun":
        line(arc(12, 12, 5), k, 0.6, 2.3)
        for i in range(8):
            line(
                [(12 + r * m.cos(i * TAU / 8), 12 + r * m.sin(i * TAU / 8)) for r in (8.3, 10.4)],
                k,
                0.6,
                2.2,
            )
    elif s == "moon":
        poly(arc(12, 12, 10, 3, 264) + arc(20.95, 3.1, 9.9, 186, 86), k, 0, 0.17)
    elif s == "sliders":
        for x, y in [(7, 5), (16.4, 12), (9, 19)]:
            rect(2, y - 1.2, 20, 2.4, k)
            dot(x, y, 3.5, k, 0.52)
            dot(x, y, 1.45, w, 0.9)
    elif s == "bolt":
        poly([(13, 1), (3, 13.85), (10.55, 13.85), (9.8, 23), (21, 9.2), (13, 9.2)], k)
    elif s == "check":
        line([(3, 12), (9, 18), (21, 5)], k, 0.74, 3.2)
    elif s == "close":
        line([(5, 5), (19, 19)], k, 0.6, 2.65)
        line([(19, 5), (5, 19)], k, 0.6, 2.65)
    elif s == "down":
        line([(5, 9), (12, 16), (19, 9)], k, 0.65, 2.8)
    else:
        raise ValueError(s)


def atlas():
    global ox, oy, label
    setup(COLS, ROWS, 96, 8)
    for i, (name, shape, color, *badges) in enumerate(MODELS):
        label = name
        ox, oy = 24 * (i % COLS), 24 * (i // COLS)
        first = len(scene.collection.objects)
        body(shape, color)
        if badges:
            for o in list(scene.collection.objects)[first:]:
                o.scale.x = o.scale.y = 0.89
                o.location.x += 0.45
                o.location.y -= 0.45
        ox -= 0.55
        oy -= 0.55
        for b in badges:
            mark(b)
    render("light", 0)
    render("dark", 1)


if __name__ == "__main__":
    desktop()
    if "--desktop" not in sys.argv:
        atlas()
