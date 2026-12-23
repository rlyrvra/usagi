#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform float u_time;
uniform float u_strength;

out vec4 finalColor;

void main() {
    // Horizontal wobble stronger toward the bottom of the sprite: a wave
    // you can SEE while the rest of the frame stands still, proving the
    // scope affects exactly the draws between set and clear.
    float sway = sin(u_time * 3.0 + fragTexCoord.y * 9.0) * (0.006 + u_strength * 0.02);
    vec2 uv = fragTexCoord + vec2(sway, 0.0);
    finalColor = texture(texture0, uv) * fragColor;
}
