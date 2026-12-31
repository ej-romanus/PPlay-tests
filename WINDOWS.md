# What else lets the laptop's RTX 2060 work flat out

Nothing here overclocks, and every switch can be put back. `selftest.py` shows what each one brings: run it before and after. Sources marked (own) were not looked up.

| What | Worth it | How, and why |
|---|---|---|
| Plugged in, with the laptop's own adapter | yes, first | On battery the card may only draw a fraction of its power (own). `selftest.py` prints "mains" and what holds the card back. |
| Power mode "Best performance" | yes | Settings > System > Power & battery > Power mode, for "Plugged in". If it is greyed out, choose the plan "Balanced" in Control Panel > Power Options. [1] A maker's own tool (fan or performance mode) goes further on many laptops (own). |
| Recorded steps (graph=1) | yes, most of all | One call from the processor starts the whole step, instead of thousands. Made for "models with high CPU overhead or small compute". [2] |
| Hardware-accelerated GPU scheduling | try it if it is off | Settings > System > Display > Graphics settings [4], then restart (own). Without it Windows hands work to the card in bundles, one after the other; with it CUDA does that itself, which helps many tiny kernels [3] (written about Linux inside Windows). Microsoft expects no large change. [5] With graph=1 less is left to gain (own). |
| Never fill the card's memory | yes | From driver 536.40 on Windows lends the card the laptop's memory, about 3 times slower in one test, and no error tells you. NVIDIA Control Panel > Manage 3D settings > Program settings > python.exe > "CUDA - Sysmem Fallback Policy" > "Prefer No Sysmem Fallback". [6] In the program: `torch.cuda.set_per_process_memory_fraction`, then too much is an error at once. [7] `selftest.py` does that. |
| Process priority "above normal" | small, harmless | In cmd: `start /b /wait /abovenormal python tr16.py NAME ...`, only for as long as it runs. Helps when other programs want the processor too (own). Not "high": Microsoft warns that others then get no time. [8] |
| Threads: T=2 | yes | One thread feeds the card and the pool's two readers fetch pieces. More threads for calculating on the processor have nothing to do and take its power and heat, which on a laptop the card shares (own). |
| `cudnn.benchmark=True` | yes, is on | Tries the ways to calculate a convolution once for each size and keeps the quickest. Only good if sizes stay the same, and here they do. [9] |
| `channels_last` with float16 | keep, is on | Meant for convolutions with mixed precision. [9] Only the network gains; the loss on float32 maps doesn't (own). |
| No questions to the card in each step | yes | `.item()`, `print`, `nonzero`, an `if` on a value of the card: each makes the processor wait until the card is done. [9] While a step is recorded they are forbidden. [10] |
| `torch.compile` | no | The part that writes code for the card (Triton) is only installed with PyTorch on Linux (its package file says so). Builds for Windows exist, but the RTX 20 cards were dropped from Triton 3.3 on, and PyTorch 2.7 and later want 3.3 or newer. [11] |
| Heat | yes, costs nothing | Hard flat surface, back edge raised, vents free (own). If `selftest.py` says "heat", the card has slowed itself down, by half or more if it is the card's emergency brake. [12] |
| Screen and sleep | yes | Set sleep to "never" while plugged in for the night, or the training stops (own). |

"Busy" is the share of time in which anything at all ran on the card [12]: 100% does not yet mean that it does as much as it can. What counts is pieces a second.

[1] support.microsoft.com/en-us/article/c2aff038-22c9-f46d-5ca0-78696fdf2de8
[2] docs.pytorch.org/docs/2.14/user_guide/torch_compiler/torch.compiler_cudagraph_trees.html
[3] developer.nvidia.com/blog/leveling-up-cuda-performance-on-wsl2-with-new-enhancements
[4] ghacks.net/2020/07/03/why-you-may-want-to-enable-hardware-accelerated-gpu-scheduling-in-windows-10
[5] devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling
[6] discuss.pytorch.org/t/documented-fix-slow-execution-pytorch-using-gpu-shared-memory/218909
[7] docs.pytorch.org/docs/2.14/generated/torch.cuda.memory.set_per_process_memory_fraction.html
[8] learn.microsoft.com/en-us/windows/desktop/ProcThread/scheduling-priorities
[9] docs.pytorch.org/tutorials/recipes/recipes/tuning_guide.html
[10] docs.pytorch.org/docs/2.14/notes/cuda.html
[11] github.com/woct0rdho/triton-windows
[12] docs.nvidia.com/deploy/nvidia-smi/index.html.md
