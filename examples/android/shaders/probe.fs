#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform float u_time;

out vec4 finalColor;

void main() {
    vec4 src = texture(texture0, fragTexCoord);
    // Tiny visible-but-gentle effect: a slow horizontal wobble, so a
    // working shader pass is obvious on a phone screen.
    float wobble = sin(u_time * 2.0 + fragTexCoord.y * 8.0) * 0.03;
    finalColor = vec4(src.rgb + wobble, src.a) * fragColor;
}
