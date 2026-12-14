//! What Blender's Math, Vector Math and Mix nodes compute, as expressions of the shader. The
//! operands are names or literals, so they may be written more than once. `None`: an
//! operation this does not know.

/// A Math node: `a`, `b`, `c` are numbers.
pub fn math(operation: &str, a: &str, b: &str, c: &str) -> Option<String> {
    Some(match operation {
        "ADD" => format!("{a} + {b}"),
        "SUBTRACT" => format!("{a} - {b}"),
        "MULTIPLY" => format!("{a} * {b}"),
        // As Blender: nothing over nothing is nothing.
        "DIVIDE" => format!("select(0.0, {a} / {b}, {b} != 0.0)"),
        "MULTIPLY_ADD" => format!("{a} * {b} + {c}"),
        // A negative base has no power here (Blender gives one for whole exponents).
        "POWER" => format!("pow(max({a}, 0.0), {b})"),
        "LOGARITHM" => format!("log(max({a}, 1e-9)) / log(max({b}, 1e-9))"),
        "SQRT" => format!("sqrt(max({a}, 0.0))"),
        "INVERSE_SQRT" => format!("inverseSqrt(max({a}, 1e-9))"),
        "ABSOLUTE" => format!("abs({a})"),
        "EXPONENT" => format!("exp({a})"),
        "MINIMUM" => format!("min({a}, {b})"),
        "MAXIMUM" => format!("max({a}, {b})"),
        "LESS_THAN" => format!("select(0.0, 1.0, {a} < {b})"),
        "GREATER_THAN" => format!("select(0.0, 1.0, {a} > {b})"),
        "SIGN" => format!("sign({a})"),
        "COMPARE" => format!("select(0.0, 1.0, abs({a} - {b}) <= max({c}, 1e-5))"),
        "ROUND" => format!("floor({a} + 0.5)"),
        "FLOOR" => format!("floor({a})"),
        "CEIL" => format!("ceil({a})"),
        "TRUNC" => format!("trunc({a})"),
        "FRACT" => format!("fract({a})"),
        "MODULO" => format!("select(0.0, {a} - {b} * trunc({a} / {b}), {b} != 0.0)"),
        "FLOORED_MODULO" => format!("select(0.0, {a} - {b} * floor({a} / {b}), {b} != 0.0)"),
        "SNAP" => format!("select(0.0, floor({a} / {b}) * {b}, {b} != 0.0)"),
        "SINE" => format!("sin({a})"),
        "COSINE" => format!("cos({a})"),
        "TANGENT" => format!("tan({a})"),
        "ARCSINE" => format!("asin(clamp({a}, -1.0, 1.0))"),
        "ARCCOSINE" => format!("acos(clamp({a}, -1.0, 1.0))"),
        "ARCTANGENT" => format!("atan({a})"),
        "ARCTAN2" => format!("atan2({a}, {b})"),
        "RADIANS" => format!("radians({a})"),
        "DEGREES" => format!("degrees({a})"),
        _ => return None,
    })
}

/// A Vector Math node: `a`, `b`, `c` are vectors, `scale` a number. The expression, and whether
/// it is a number (the node's Value output) and not a vector.
pub fn vector(operation: &str, a: &str, b: &str, c: &str, scale: &str) -> Option<(String, bool)> {
    let one = |text: String| Some((text, false));
    let number = |text: String| Some((text, true));
    match operation {
        "ADD" => one(format!("{a} + {b}")),
        "SUBTRACT" => one(format!("{a} - {b}")),
        "MULTIPLY" => one(format!("{a} * {b}")),
        "DIVIDE" => one(format!("{a} / {b}")),
        "MULTIPLY_ADD" => one(format!("{a} * {b} + {c}")),
        "SCALE" => one(format!("{a} * {scale}")),
        "CROSS_PRODUCT" => one(format!("cross({a}, {b})")),
        // As Blender: a vector of no length stays one.
        "NORMALIZE" => one(format!("{a} * inverseSqrt(max(dot({a}, {a}), 1e-16))")),
        "REFLECT" => one(format!("reflect({a}, {b} * inverseSqrt(max(dot({b}, {b}), 1e-16)))")),
        "ABSOLUTE" => one(format!("abs({a})")),
        "MINIMUM" => one(format!("min({a}, {b})")),
        "MAXIMUM" => one(format!("max({a}, {b})")),
        "FLOOR" => one(format!("floor({a})")),
        "CEIL" => one(format!("ceil({a})")),
        "FRACTION" => one(format!("fract({a})")),
        "SINE" => one(format!("sin({a})")),
        "COSINE" => one(format!("cos({a})")),
        "TANGENT" => one(format!("tan({a})")),
        "LENGTH" => number(format!("length({a})")),
        "DISTANCE" => number(format!("distance({a}, {b})")),
        "DOT_PRODUCT" => number(format!("dot({a}, {b})")),
        _ => None,
    }
}

/// Two colours blended as a Mix node (or the old Mix RGB) does, `factor` between 0 and 1.
pub fn blend(kind: &str, factor: &str, a: &str, b: &str) -> Option<String> {
    Some(match kind {
        "MIX" => format!("mix({a}, {b}, {factor})"),
        "ADD" => format!("mix({a}, {a} + {b}, {factor})"),
        "MULTIPLY" => format!("mix({a}, {a} * {b}, {factor})"),
        "SUBTRACT" => format!("mix({a}, {a} - {b}, {factor})"),
        "DIFFERENCE" => format!("mix({a}, abs({a} - {b}), {factor})"),
        "DARKEN" => format!("mix({a}, min({a}, {b}), {factor})"),
        "LIGHTEN" => format!("max({a}, {b} * {factor})"),
        "SCREEN" => format!("vec3<f32>(1.0) - (vec3<f32>(1.0 - {factor}) + (vec3<f32>(1.0) - {b}) * {factor}) * (vec3<f32>(1.0) - {a})"),
        _ => return None,
    })
}
