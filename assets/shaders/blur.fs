#version 330

uniform float _current_time = 0.3;
uniform vec2 _resolution = vec2(500, 500);
uniform bool _vertical = false;

uniform sampler2D texture0;

void main() {
    vec4 sum = vec4(0);

    const float WEIGHTS[23] = float[23](0.00016946302085487993, 0.0005384452125106476, 0.0015324725096798888, 0.003906844974498087, 0.008921534573694384, 0.01824867096751651, 0.03343500967683551, 0.0548722727818746, 0.0806659663153134, 0.10622264115072638, 0.12529447276211558, 0.13238441210876034, 0.12529447276211558, 0.10622264115072638, 0.0806659663153134, 0.0548722727818746, 0.03343500967683551, 0.01824867096751651, 0.008921534573694384, 0.003906844974498087, 0.0015324725096798888, 0.0005384452125106476, 0.00016946302085487993);

    for(int i = 0; i < 23; ++i) {
        float w = WEIGHTS[i];
        vec2 p = gl_FragCoord.xy;
        if(_vertical) {
            p.y += i - 11;
        } else {
            p.x += i - 11;
        }
        vec2 uv = p / _resolution;
        vec4 source = texture2D(texture0, uv);
        sum += source * w;
    }

    gl_FragColor = sum;
}
