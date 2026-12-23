#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;

out vec4 finalColor;

void main() {
    // Constant red regardless of the source pixels: the smoke draws a
    // sprite through this scope and reads the pixel back, so PASS proves
    // the quad went through the custom program (not the default shader).
    finalColor = vec4(1.0, 0.0, 0.0, 1.0);
}
