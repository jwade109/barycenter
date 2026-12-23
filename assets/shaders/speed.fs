#version 330

uniform sampler2D texture0;
uniform float _current_time = 0.3;
uniform vec2 _resolution = vec2(500, 300);

float hash(float n) { return fract(sin(n) * 753.5453123); }

vec4 noised(in vec3 x) {
  vec3 p = floor(x);
  vec3 w = fract(x);
  vec3 u = w * w * (3.0 - 2.0 * w);
  vec3 du = 6.0 * w * (1.0 - w);

  float n = p.x + p.y * 157.0 + 113.0 * p.z;

  float a = hash(n + 0.0);
  float b = hash(n + 1.0);
  float c = hash(n + 157.0);
  float d = hash(n + 158.0);
  float e = hash(n + 113.0);
  float f = hash(n + 114.0);
  float g = hash(n + 270.0);
  float h = hash(n + 271.0);

  float k0 = a;
  float k1 = b - a;
  float k2 = c - a;
  float k3 = e - a;
  float k4 = a - b - c + d;
  float k5 = a - c - e + g;
  float k6 = a - b - e + f;
  float k7 = -a + b + c - d + e - f - g + h;

  return vec4(k0 + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y +
                  k5 * u.y * u.z + k6 * u.z * u.x + k7 * u.x * u.y * u.z,
              du * (vec3(k1, k2, k3) + u.yzx * vec3(k4, k5, k6) +
                    u.zxy * vec3(k6, k4, k5) + k7 * u.yzx * u.zxy));
}

void main() {
  gl_FragColor = vec4(0);
  vec2 size = textureSize(texture0, 0);
  vec2 uv = gl_FragCoord.xy / _resolution;

  vec2 t = gl_FragCoord.xy;

  t += _current_time;

  vec3 p = vec3(gl_FragCoord.xy / 12, _current_time / 3);

  vec3 q = (p + vec3(92.24, 0.392, 5.314)) * 1.3;
  vec3 r = (q + vec3(53.290, 67.3123, 3.231)) * 1.8;
  vec4 offset = noised(p) + noised(-q) + noised(r);

  vec4 sample = texture2D(texture0, uv + offset.xy * 16 / size);

  gl_FragColor = sample;
}
