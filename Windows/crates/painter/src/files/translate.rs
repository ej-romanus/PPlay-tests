//! From mpv's language to the one that Direct3D's compiler takes.

use glslang::{Compiler, CompilerOptions, ShaderInput, ShaderMessage, ShaderSource, ShaderStage, SourceLanguage, SpirvVersion, Target, VulkanVersion};
use spirv_cross2::compile::CompilableTarget;
use spirv_cross2::compile::hlsl::{BindTarget, HlslShaderModel, RegisterBinding, ResourceBinding};
use spirv_cross2::spirv::ExecutionModel;
use spirv_cross2::{Module, targets::Hlsl};

/// What goes wrong is for the log: it is about the file's own lines.
pub fn translate(program: &str, is_worked_out: bool) -> Result<String, String> {
    let words = {
        let compiler = Compiler::acquire().ok_or("The translator can't begin.")?;
        let options = CompilerOptions { source_language: SourceLanguage::GLSL, target: Target::Vulkan { version: VulkanVersion::Vulkan1_1, spirv_version: SpirvVersion::SPIRV1_3 }, version_profile: None, messages: ShaderMessage::DEFAULT };
        let source = ShaderSource::from(program);
        let stage = if is_worked_out { ShaderStage::Compute } else { ShaderStage::Fragment };
        let input = ShaderInput::new(&source, stage, &options, None::<&[(&str, Option<&str>)]>, None).map_err(|problem| problem.to_string())?;
        compiler.create_shader(input).and_then(|shader| shader.compile()).map_err(|problem| problem.to_string())?
    };
    fn wrong(problem: impl std::fmt::Display) -> String { problem.to_string() }
    let mut compiler = spirv_cross2::Compiler::<Hlsl>::new(Module::from_words(&words)).map_err(wrong)?;
    let model = if is_worked_out { ExecutionModel::GLCompute } else { ExecutionModel::Fragment };
    let none = BindTarget { cbv: None, uav: None, srv: None, sampler: None };
    let place = |register| Some(RegisterBinding { register, space: 0 });
    for at in 0..16 { compiler.add_resource_binding(model, ResourceBinding::from_qualified(0, at), &BindTarget { srv: place(at), sampler: place(at), ..none.clone() }).map_err(wrong)? }
    compiler.add_resource_binding(model, ResourceBinding::from_qualified(0, 16), &BindTarget { uav: place(0), ..none.clone() }).map_err(wrong)?;
    compiler.add_resource_binding(model, ResourceBinding::from_qualified(1, 0), &BindTarget { cbv: place(0), ..none }).map_err(wrong)?;
    let mut options = Hlsl::options();
    options.shader_model = HlslShaderModel::ShaderModel5_0;
    Ok(compiler.compile(&options).map_err(wrong)?.to_string())
}
