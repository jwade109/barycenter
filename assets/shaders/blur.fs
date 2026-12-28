#version 330

in vec2 fragTexCoord;
uniform sampler2D texture0;
uniform float _threshold = 1;
uniform int _radius = 12;
uniform float _magnitude = 400;
uniform bool _vertical = true;

uniform float _current_time = 0.0;

vec3 threshold(vec4 color) {
  if (length(color.xyz) > _threshold) {
    return color.xyz;
  } else {
    return vec3(0);
  }
}

vec3 sample_color(vec2 pixel) {
  vec4 source = texture2D(texture0, pixel);
  return threshold(source);
}

void main() {
  vec2 size = textureSize(texture0, 0);
  vec2 uv = fragTexCoord;

  uv.y = size.y - uv.y;

  vec3 sum = vec3(0);
  float n_weights = 0;

  vec2 dir = vec2(1, 0);
  if (_vertical) {
    dir = vec2(0, 1);
  }

  int r = _radius;
  float a = 0.0;

  for (int x = -r; x <= r; x += 1) {
    float r2 = x * x;
    float w = 1.0 / (1 + 40 * r2);
    vec2 offset = x * dir;
    n_weights += w;
    vec2 p = fragTexCoord + offset / size;
    sum += sample_color(p) * _magnitude * w;
    a =+ 1 / (_magnitude * w);
  }

  vec4 c = vec4(sum / n_weights, length(sum.rgb));

  // vec4 sample = texture2D(texture0, fragTexCoord);

  gl_FragColor = c;
}
