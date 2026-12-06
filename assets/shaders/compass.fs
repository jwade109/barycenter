#version 330

uniform vec2 _resolution = vec2(1200, 800);
uniform float _current_time = 0.3;
uniform vec2 _mouse_pos = vec2(400, 500);

float sdArc(in vec2 p, in vec2 sc, in float ra, float rb) {
    // sc is the sin/cos of the arc's aperture
    p.x = abs(p.x);
    return ((sc.y * p.x > sc.x * p.y) ? length(p - sc * ra) : abs(length(p) - ra)) - rb;
}

float sdRing(in vec2 p, in vec2 n, in float r, in float th) {
    p.x = abs(p.x);
    p = mat2(n.x, n.y, -n.y, n.x) * p;
    return max(abs(length(p) - r) - th * 0.5, length(vec2(p.x, max(0.0, abs(r - p.y) - th * 0.5))) * sign(p.x));
}

float sdSegment(in vec2 p, in vec2 a, in vec2 b) {
    vec2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

float sdCircle(vec2 p, float r, float t) {
    float d = abs(length(p) - r) - t;
    return d;
}

mat2 rot2d(float angle) {
    float s = sin(angle);
    float c = cos(angle);
    return mat2(c, -s, s, c);
}

float sdTriangleIsosceles(in vec2 p, in vec2 q) {
    p.x = abs(p.x);
    vec2 a = p - q * clamp(dot(p, q) / dot(q, q), 0.0, 1.0);
    vec2 b = p - q * vec2(clamp(p.x / q.x, 0.0, 1.0), 1.0);
    float s = -sign(q.y);
    vec2 d = min(vec2(dot(a, a), s * (p.x * q.y - p.y * q.x)), vec2(dot(b, b), s * (p.y - q.y)));
    return -sqrt(d.x) * sign(d.y);
}

vec2 angle2vec(float angle) {
    return vec2(cos(angle), sin(angle));
}

void main() {

    vec2 center = _resolution / 2;

    vec2 uv = gl_FragCoord.xy / _resolution;
    uv.y = -uv.y;

    // normalized pixel coordinates
    vec2 p = (2.0 * gl_FragCoord.xy - _resolution.xy) / min(_resolution.x, _resolution.y);

    p = (gl_FragCoord.xy - center) * 1.0;

    float sdf = 9999999;
    float t_start = pow(sin(_current_time / 3), 2);
    const float th = 15;

    float triangle_width = 20;
    float triangle_height = 25;

    for(int i = 0; i < 6; ++i) {
        float t = pow(t_start, (i + 1.0) / 3);
        float a = t * 3.14159 * 5;
        vec2 cs = vec2(cos(a), sin(a));
        float ra = 20 + 24 * i;
        float d = sdRing(p, cs, ra, th);
        sdf = min(d, sdf);
    }

    for(int i = 0; i < 36; ++i) {
        float a = i * 3.1415926 * 2 / 36 + _current_time / 30;
        vec2 p1 = angle2vec(a) * 510;
        vec2 p2 = angle2vec(a) * 540;

        float d = sdSegment(p, p1, p2) - 4;
        sdf = min(sdf, d);
    }

    {
        float d = sdCircle(p, 525, 2);
        sdf = min(sdf, d);
    }

    {
        float w = 1.0 - smoothstep(-2, 2, sdf);
        float g = (1 - length(p) / 500) * 0.2;
        float ss = smoothstep(500, 650, length(p));
        ss = round(ss * 7) / 7;
        float a = 0.6 - ss;

        vec4 gc = vec4(g, g, g, a);
        vec4 wc = vec4(w, w, w, w);

        gl_FragColor.rgb = gc.rgb + wc.rgb;
        gl_FragColor.a = max(gc.a, wc.a);
    }

    {
        vec2 p = vec2(0, 500) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height));
        float r = 0.8 * smoothstep(1, -1, d);
        gl_FragColor.r += r;
    }

    {
        vec2 p = p * rot2d(_current_time / 2 + sin(_current_time) / 3 + sin(_current_time / 10) * 4);
        p = vec2(0, 485) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height));
        float g = 0.8 * smoothstep(1, -1, d);
        gl_FragColor.g += g;
    }

    {
        vec2 p = p * rot2d(2.1);
        p = vec2(0, 485) - p;
        float d = sdTriangleIsosceles(p, vec2(triangle_width, triangle_height));
        float g = 0.8 * smoothstep(1, -1, d);
        gl_FragColor.rg += g;
    }

    {
        float dx = abs(gl_FragCoord.x - _mouse_pos.x);
        float v1 = 1.0 - smoothstep(0, 1, dx);
        gl_FragColor.rgba += vec4(v1 * 0.5);
        float dy = abs(gl_FragCoord.y - _mouse_pos.y);
        float v2 = 1.0 - smoothstep(0, 1, dy);
        gl_FragColor.rgba += vec4(v2 * 0.5);
    }
}
