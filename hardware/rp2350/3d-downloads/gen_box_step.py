#!/usr/bin/env python3
"""Write a colored STEP (AP214) made of axis-aligned boxes. Units mm.

Usage: gen_box_step.py molex|l76  OUT.step
Model frame = KiCad footprint frame, Y up (model_y = -footprint_y).
"""
import sys


class Step:
    def __init__(self):
        self.lines = []
        self.n = 0

    def add(self, text):
        self.n += 1
        self.lines.append(f"#{self.n} = {text};")
        return self.n

    def ref(self, i):
        return f"#{i}"


def box_faces():
    # vertex index bits: x=1, y=2, z=4. Faces CCW seen from outside.
    return [
        ([0, 2, 6, 4], (-1, 0, 0)),
        ([1, 5, 7, 3], (1, 0, 0)),
        ([0, 4, 5, 1], (0, -1, 0)),
        ([2, 3, 7, 6], (0, 1, 0)),
        ([0, 1, 3, 2], (0, 0, -1)),
        ([4, 6, 7, 5], (0, 0, 1)),
    ]


def f(v):
    return ",".join(f"{x:.6f}" for x in v)


def write(boxes, path, product):
    s = Step()
    app = s.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')")
    s.add(f"APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})")
    pctx = s.add(f"PRODUCT_CONTEXT('',#{app},'mechanical')")
    prod = s.add(f"PRODUCT('{product}','{product}','',(#{pctx}))")
    pdf = s.add(f"PRODUCT_DEFINITION_FORMATION('','',#{prod})")
    pdc = s.add(f"PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')")
    pd = s.add(f"PRODUCT_DEFINITION('design','',#{pdf},#{pdc})")
    pds = s.add(f"PRODUCT_DEFINITION_SHAPE('','',#{pd})")

    o = s.add("CARTESIAN_POINT('',(0.,0.,0.))")
    zd = s.add("DIRECTION('',(0.,0.,1.))")
    xd = s.add("DIRECTION('',(1.,0.,0.))")
    axis0 = s.add(f"AXIS2_PLACEMENT_3D('',#{o},#{zd},#{xd})")

    u_len = s.add("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )")
    u_ang = s.add("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )")
    u_sol = s.add("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )")
    unc = s.add(f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#{u_len},'distance_accuracy_value','confusion accuracy')")
    ctx = s.add(
        f"( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc})) "
        f"GLOBAL_UNIT_ASSIGNED_CONTEXT((#{u_len},#{u_ang},#{u_sol})) REPRESENTATION_CONTEXT('Context3D','3D Context with UNIT and UNCERTAINTY') )"
    )

    breps = []
    styled = []
    for (x0, x1, y0, y1, z0, z1, rgb, name) in boxes:
        vs = []
        for i in range(8):
            p = (x1 if i & 1 else x0, y1 if i & 2 else y0, z1 if i & 4 else z0)
            c = s.add(f"CARTESIAN_POINT('',({f(p)}))")
            vs.append((s.add(f"VERTEX_POINT('',#{c})"), p))
        edges = {}

        def edge(a, b):
            key = (min(a, b), max(a, b))
            if key not in edges:
                pa, pb = vs[key[0]][1], vs[key[1]][1]
                d = [pb[k] - pa[k] for k in range(3)]
                L = sum(t * t for t in d) ** 0.5
                dd = s.add(f"DIRECTION('',({f([t / L for t in d])}))")
                vec = s.add(f"VECTOR('',#{dd},{L:.6f})")
                pt = s.add(f"CARTESIAN_POINT('',({f(pa)}))")
                ln = s.add(f"LINE('',#{pt},#{vec})")
                ec = s.add(f"EDGE_CURVE('',#{vs[key[0]][0]},#{vs[key[1]][0]},#{ln},.T.)")
                edges[key] = ec
            return edges[key], (a < b)

        faces = []
        for idx, n in box_faces():
            oes = []
            for k in range(4):
                a, b = idx[k], idx[(k + 1) % 4]
                ec, same = edge(a, b)
                oes.append(s.add(f"ORIENTED_EDGE('',*,*,#{ec},{'.T.' if same else '.F.'})"))
            loop = s.add(f"EDGE_LOOP('',({','.join('#%d' % e for e in oes)}))")
            bound = s.add(f"FACE_OUTER_BOUND('',#{loop},.T.)")
            p0 = vs[idx[0]][1]
            p1 = vs[idx[1]][1]
            rd = [p1[k] - p0[k] for k in range(3)]
            L = sum(t * t for t in rd) ** 0.5
            pp = s.add(f"CARTESIAN_POINT('',({f(p0)}))")
            nd = s.add(f"DIRECTION('',({f(n)}))")
            rdd = s.add(f"DIRECTION('',({f([t / L for t in rd])}))")
            ap = s.add(f"AXIS2_PLACEMENT_3D('',#{pp},#{nd},#{rdd})")
            pl = s.add(f"PLANE('',#{ap})")
            faces.append(s.add(f"ADVANCED_FACE('',(#{bound}),#{pl},.T.)"))
        shell = s.add(f"CLOSED_SHELL('',({','.join('#%d' % x for x in faces)}))")
        br = s.add(f"MANIFOLD_SOLID_BREP('{name}',#{shell})")
        breps.append(br)

        col = s.add(f"COLOUR_RGB('',{rgb[0]:.4f},{rgb[1]:.4f},{rgb[2]:.4f})")
        fac = s.add(f"FILL_AREA_STYLE_COLOUR('',#{col})")
        fas = s.add(f"FILL_AREA_STYLE('',(#{fac}))")
        ssfa = s.add(f"SURFACE_STYLE_FILL_AREA(#{fas})")
        sss = s.add(f"SURFACE_SIDE_STYLE('',(#{ssfa}))")
        ssu = s.add(f"SURFACE_STYLE_USAGE(.BOTH.,#{sss})")
        psa = s.add(f"PRESENTATION_STYLE_ASSIGNMENT((#{ssu}))")
        styled.append(s.add(f"STYLED_ITEM('color',(#{psa}),#{br})"))

    items = ",".join(f"#{b}" for b in breps)
    rep = s.add(f"ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{axis0},{items}),#{ctx})")
    s.add(f"SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})")
    s.add(f"MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({','.join('#%d' % x for x in styled)}),#{ctx})")

    with open(path, "w") as fh:
        fh.write("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('rough stand-in model'),'2;1');\n")
        fh.write(f"FILE_NAME('{product}.step','2026-11-27T00:00:00',('peeple-beeper'),(''),'gen_box_step.py','','');\n")
        fh.write("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n")
        fh.write("\n".join(s.lines))
        fh.write("\nENDSEC;\nEND-ISO-10303-21;\n")


BLACK = (0.12, 0.12, 0.13)
GREY = (0.25, 0.25, 0.27)
TAN = (0.80, 0.72, 0.55)
GOLD = (0.85, 0.70, 0.25)
SILVER = (0.75, 0.75, 0.78)
PCB_GREEN = (0.10, 0.35, 0.18)


def molex():
    # Footprint frame: model_y = -fp_y.  Housing fp_y 0.19..4.19 -> y -4.19..-0.19
    b = []
    b.append((-8.8, 8.8, -4.19, -0.19, 0.05, 1.5, BLACK, "housing"))
    b.append((-8.8, 8.8, -4.19, -2.4, 1.5, 1.9, TAN, "actuator"))
    for sx in (-1, 1):
        x0, x1 = sorted((sx * 8.8, sx * 9.6))
        b.append((x0, x1, -2.89, 1.06, 0.05, 1.0, BLACK, f"wing{sx}"))
    for i in range(14):
        x = -6.5 + i
        # contact reaches from under the housing out to the pad centre/ahead of it
        b.append((x - 0.15, x + 0.15, 0.41, 1.41 + 0.0, 0.0, 0.15, GOLD, f"pin{i + 1}"))
        b.append((x - 0.15, x + 0.15, -0.19, 0.41, 0.0, 0.15, GOLD, f"pinroot{i + 1}"))
    for sx in (-1, 1):
        x0, x1 = sorted((sx * 8.3, sx * 10.3))
        b.append((x0, x1, -2.44, -1.14, 0.0, 0.15, SILVER, f"mp{sx}"))
        x0, x1 = sorted((sx * 8.3, sx * 9.6))
        b.append((x0, x1, -2.44, -1.14, 0.0, 0.5, SILVER, f"mpup{sx}"))
    return b


def l76():
    # Footprint Fab: x +-4.85, y -5.05..5.05; module height ~2.5
    b = []
    b.append((-4.85, 4.85, -5.05, 5.05, 0.1, 0.8, PCB_GREEN, "substrate"))
    b.append((-4.6, 4.6, -4.8, 4.8, 0.8, 2.5, SILVER, "shield"))
    for sx in (-1, 1):
        for i in range(9):
            y = -4.4 + 1.1 * i
            x0, x1 = sorted((sx * 3.95, sx * 5.75))
            b.append((x0, x1, y - 0.4, y + 0.4, 0.0, 0.1, GOLD, f"pad{sx}_{i}"))
    return b


if __name__ == "__main__":
    kind, out = sys.argv[1], sys.argv[2]
    if kind == "molex":
        write(molex(), out, "Molex_200528-0140_rough")
    else:
        write(l76(), out, "Quectel_L76_rough")
