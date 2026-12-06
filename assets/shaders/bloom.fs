/**
------------ one pass bloom shader ------------

    author: Richman Stewart

    applies a gaussian blur horizontally and vertically
    and applies it on top of the original texture

------------------ use ------------------------

    bloom_size - defines the spread x and y
    bloom_intensity - bloom intensity

**/

#version 330

// in vec4 v_colour;
// in vec2 tex_coord;
// out vec4 pixel;

in vec2 fragTexCoord;
uniform sampler2D texture0;

uniform vec4 colDiffuse = vec4(1);

out vec4 FragColor;

const float samples = 3.0;          // Pixels per axis; higher = bigger glow, worse performance
const float quality = 0.2;          // Defines size factor: Lower = smaller glow, better quality

void main() {
    vec4 sum = vec4(0);
    vec2 size = textureSize(texture0, 0);
    vec2 sizeFactor = vec2(1) / size * quality;

    vec2 uv = fragTexCoord;

    uv.y = size.y - uv.y;

    // Texel color fetching from texture sampler
    vec4 source = texture2D(texture0, uv);

    // int range = int((samples - 1) / 2);

    // for(int x = -range; x <= range; x++) {
    //     for(int y = -range; y <= range; y++) {
    //         sum += texture2D(texture0, uv + vec2(x, y) * sizeFactor);
    //     }
    // }

    // Calculate final fragment color
    FragColor = 1.2 * source; // ((sum/(samples*samples)) + source)*colDiffuse;
}
