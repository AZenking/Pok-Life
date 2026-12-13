"""Local 3D locomotion rig for the two turtles with broken GLB bind meshes.

The face is projected from the supplied 512px BDSP frame in the head's own
coordinates. Feet travel on a stance/swing cycle, independently of the shell.
"""

from math import cos, pi, sin

import cv2
import numpy as np
from scipy.spatial.transform import Rotation

VS = """
#version 330
uniform mat4 part;
uniform mat3 view;
in vec3 sphere;
out vec3 local;
out vec3 norm;
void main(){
    vec3 p=view*(part*vec4(sphere,1)).xyz;
    gl_Position=vec4(p.x/3.4,(p.y-2.48)/3.4,-p.z*.16,1.);
    norm=view*transpose(inverse(mat3(part)))*sphere;
    local=sphere;
}
"""
FS = """
#version 330
uniform sampler2D face;
uniform vec3 pigment;
uniform int kind;
uniform bool evolved;
in vec3 local;
in vec3 norm;
out vec4 frag;
void main(){
    vec3 n=normalize(norm);
    vec3 p=normalize(local);
    float k=clamp(dot(n,normalize(vec3(-.44,.85,.6))),0.,1.);
    float rim=1.-smoothstep(0.,.45,abs(n.z));
    vec3 base=pigment;
    if(kind==2){ // cream plastron scutes
        float seam=min(abs(abs(p.y)-.32),abs(abs(p.x)-(.49-.08*abs(p.y))));
        if(abs(p.y)>.32) seam=min(seam,abs(p.x));
        base*=1.-.29*(1.-smoothstep(.004,.023,seam));
    }
    if(kind==3){ // carapace
        vec2 a=abs(p.xy);
        float h=max(a.x*.866+a.y*.5,a.y);
        float seam=abs(h-.425);
        if(h>.425) seam=min(seam,min(abs(a.x*.5-a.y*.866),a.x));
        base*=1.-.45*(1.-smoothstep(.006,.035,seam));
    }
    if(kind==4){ // curled tail
        float r=length(p.yz);
        float a=atan(p.y,p.z);
        float spiral=abs(fract(r*1.42-a*.159)-.5);
        if (r>.1 && abs(p.x)>.5) base*=1.-.26*(1.-smoothstep(.013,.07,spiral));
    }
    vec3 color=base*(.79+.30*k-.09*rim+.045*n.y)+.035*k;
    if(kind==1){
        float a=evolved?.26:.35;
        vec2 center=evolved?vec2(246,183):vec2(235,129);
        vec2 radius=evolved?vec2(87,84):vec2(105,100);
        vec2 xy=vec2(abs(p.x)*cos(a)-p.z*sin(a),-p.y);
        vec3 tex=texture(face,(center+xy*radius)/512.).rgb;
        float blend=smoothstep(.04,.35,p.z)*(1.-smoothstep(.76,.94,abs(p.y)));
        color=mix(color,tex,blend);
    }
    frag=vec4(color,1.);
}
"""


def rotation(x=0.0, y=0.0, z=0.0):
    return Rotation.from_euler("xyz", [x, y, z]).as_matrix()


class Turtle:
    def __init__(self, baker, number, face, sleeping):
        self.evolved = number == 8
        self.baker = baker
        self.skin = (184, 203, 249) if self.evolved else (126, 209, 232)
        self.shell = (140, 89, 68) if self.evolved else (182, 105, 70)
        ctx = baker.ctx
        self.prog = ctx.program(vertex_shader=VS, fragment_shader=FS)
        self.prog["evolved"].value = self.evolved
        self.tex = ctx.texture((512, 512), 4, face.tobytes())
        self.tex.build_mipmaps()
        self.sleeping = ctx.texture((512, 512), 4, sleeping.tobytes())
        self.sleeping.build_mipmaps()
        y, x = np.mgrid[0:21, 0:33]
        lon, lat = x * pi / 16, y * pi / 20
        points = np.stack(
            (np.sin(lon) * np.sin(lat), np.cos(lat), np.cos(lon) * np.sin(lat)), axis=-1
        )
        i = (y * 33 + x)[:-1, :-1]
        indices = np.stack((i, i + 1, i + 33, i + 1, i + 34, i + 33), axis=-1)
        self.vb = ctx.buffer(points.astype("f4"))
        self.ib = ctx.buffer(indices.astype("u4"))
        self.vao = ctx.vertex_array(self.prog, [(self.vb, "3f", "sphere")], self.ib)
        self.views = [rotation(0.09, i * pi / 4).T.astype("f4").tobytes() for i in range(8)]

    def release(self):
        for obj in (self.vao, self.ib, self.vb, self.tex, self.sleeping, self.prog):
            obj.release()

    def model(self, name, t):
        fast = name == "run"
        move = name in ("walk", "run")
        hop = name == "hop"
        phase = t * 2 * pi
        swing = sin(phase) if move else 0.0
        step = cos(phase) if move else 0.0
        crouch = sin(pi * t) ** 2 if hop else 0.0
        chew = sin(phase) ** 2 if name == "eat" else 0.0
        groom = sin(phase) if name == "groom" else 0.0
        breath = sin(phase) if name in ("idle", "sleep") else 0.0
        waking = max(0.0, 1.0 - t * 1.8) if name == "wake" else 0.0
        doze = 1.0 if name == "sleep" else waking
        stretch = sin(pi * t) ** 2 if name == "wake" else 0.0
        bob = (
            (0.14 if fast else 0.08) * swing * swing
            - 0.17 * crouch
            + 0.035 * breath
            - 0.21 * doze
            + 0.08 * stretch
        )
        root = np.array([0.0, 1.64 + bob, 0.0])
        back = rotation(
            (0.23 if fast else 0.08) + 0.07 * chew,
            0.12 * step + 0.14 * groom,
            0.055 * step - 0.09 * groom,
        )
        pieces = []

        def part(at, radii, color, mat, kind=0):
            transform = np.eye(4)
            transform[:3, :3] = mat * radii
            transform[:3, 3] = at
            pieces.append((transform.T.astype("f4").tobytes(), tuple(c / 255 for c in color), kind))

        cream = (253, 231, 175)
        pearl = (244, 240, 226)

        def body(x, y, z):
            return root + back @ [x, y, z]

        part(body(0, 0, -0.32), (1.11, 1.27, 0.91), self.shell, back, 3)
        part(body(0, 0, 0.09), (1.17, 1.31, 0.38), pearl, back)
        part(body(0, 0, 0.21), (1.06, 1.22, 0.78), cream, back, 2)
        # Tail stays attached to the shell and counterbalances the legs.
        tip = rotation(-0.18 + 0.10 * swing + 0.12 * breath, 0.21 * step, 0.0)
        tail = (211, 231, 250) if self.evolved else self.skin
        part(body(0, -0.60, -1.05), (0.34, 0.33, 0.73), tail, tip)
        part(body(0.24 * step, -0.30, -1.55), (0.47, 0.61, 0.55), tail, tip, 4)
        if self.evolved:
            part(body(0.24 * step, 0.15, -1.85), (0.35, 0.45, 0.4), tail, tip, 4)
        # The head turns independently of the rocking torso.
        h = body(0, 1.65 - 0.10 * chew - 0.14 * doze, 0.30 + 0.15 * doze)
        hr = rotation(
            0.045 * swing + 0.31 * chew + 0.25 * doze - 0.21 * stretch + 0.08 * breath,
            0.65 * groom - 0.045 * step + 0.1 * breath,
            -0.035 * step - 0.2 * doze,
        )
        part(h, (1.045, 0.975, 1.005), self.skin, hr, 1)
        for side in (-1, 1):
            if self.evolved:
                for x, y, z, l in ((0.88, 0.77, -0.32, 0.72), (0.99, 0.60, -0.39, 0.49)):
                    part(
                        h + hr @ [side * x, y, z],
                        (0.205, l, 0.285),
                        (197, 226, 249),
                        hr @ rotation(-0.51, 0, -0.45 * side),
                    )
            shoulder = body(side * 0.94, 0.50, 0.35)
            arm = back @ rotation(
                -0.39
                + (0.94 if fast else 0.76) * step * side
                - 1.35 * chew
                - 1.68 * max(0.0, side * groom),
                0,
                side * (0.42 + 0.85 * crouch + 1.47 * stretch - 0.24 * doze),
            )
            part(shoulder + arm @ [0, -0.34, 0], (0.34, 0.64, 0.35), self.skin, arm)
            if self.evolved:
                for d in (-1, 0, 1):
                    part(shoulder + arm @ [d * 0.13, -0.94, 0.06], (0.07, 0.14, 0.07), pearl, arm)
            # Opposite legs: flat foot through stance, clearance on the return.
            lift = max(0.0, -swing * side)
            stride = (0.86 if fast else 0.62) * step * side
            ankle = np.array(
                [0.71 * side, 0.21 + (0.54 if fast else 0.34) * lift**1.5 + 0.32 * crouch, stride]
            )
            hip = body(0.68 * side, -0.59, 0.02)
            leg = ankle - hip
            r = rotation(-np.arctan2(leg[2], -leg[1]), 0, 0)
            part((ankle + hip) / 2, (0.37, np.linalg.norm(leg) / 2 + 0.24, 0.39), self.skin, r)
            shoe = rotation(-0.2 * lift, side * 0.15, 0)
            part(ankle + shoe @ [0, 0, 0.13], (0.38, 0.212, 0.52), self.skin, shoe)
            if self.evolved:
                for d in (-1, 0, 1):
                    part(
                        ankle + shoe @ [d * 0.16, -0.06, 0.56 - 0.05 * abs(d)],
                        (0.085, 0.09, 0.15),
                        pearl,
                        shoe,
                    )
        return pieces

    def render(self, name, count, dirs):
        tile = 288
        rows = []
        fb = self.baker.fb
        for f in range(count):
            closed = name == "sleep" or (name == "wake" and f < 8) or (name == "idle" and f == 22)
            (self.sleeping if closed else self.tex).use()
            models = self.model(name, f / count)
            fb.clear()
            for d in range(dirs):
                fb.viewport = tile * (d % 4), tile * (d // 4), tile, tile
                self.prog["view"].write(
                    self.views[d] if dirs > 1 else rotation(0.09, -0.31).T.astype("f4").tobytes()
                )
                for mat, color, kind in models:
                    self.prog["kind"].value = kind
                    self.prog["part"].write(mat)
                    self.prog["pigment"].value = color
                    self.vao.render()
            pixels = np.frombuffer(fb.read((0, 0, 4 * tile, 2 * tile), components=4), "u1").reshape(
                2 * tile, 4 * tile, 4
            )
            row = []
            for d in range(dirs):
                x, y = tile * (d % 4), tile * (d // 4)
                im = pixels[y : y + tile, x : x + tile][::-1]
                l, t, w, h = cv2.boundingRect(im[:, :, 3])
                if min(l, t, tile - l - w, tile - t - h) <= 0:
                    raise ValueError("Clipped turtle")
                row.append((l, t, im[t : t + h, l : l + w].copy()))
            rows.append(row)
        return name, rows, dirs, False
