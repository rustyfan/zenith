# Compact Sobol dimensions for Zenith path tracing

**Decision.** The user selected A. Keep Owen-scrambled Sobol for camera jitter and all three inputs to each surface scattering event. Pack those triples consecutively. For each aligned block of 16 samples per pixel (SPP), the second direction pair covers all 16 cells of a $4\times4$ grid, up from four. One camera–direction pair covers two of four quadrants, down from four. The effect on Living Room variance at equal GPU time remains open.

**Status.** Research complete. The engine still uses stride five. No candidate has been implemented or benchmarked in this study.

[Decision criteria](#question-and-decision-criteria) · [Coverage proof](#exact-coverage-of-the-second-direction-pair) · [Ranking](#comparison-and-confirmed-choice) · [Living Room data](#existing-living-room-evidence) · [Pending checks](#gaps-between-proof-and-practice) · [Sources](#project-sources)

## Question and decision criteria

Does every random input need Owen-scrambled Sobol after removing environment next-event estimation (NEE) and multiple importance sampling (MIS)? **No.** The estimator requires the right joint distribution along a path. Several sampling methods can provide it in the ideal model. Their correlations across paths and GPU costs determine their usefulness.

The baseline is Zenith `main-dev` at `44d2463ba93acf8f3102d2a1745d79dc5e10dd08`. The parent `378ac18cbaf352709093e6ad2bec1616b3f66fc9` removed environment NEE and MIS. The intervening changes affect documentation and skills only. All [project sources](#project-sources) below refer to the baseline.

- **Primary objective.** Minimize variance in linear HDR RGB at a fixed path-tracing GPU time on the Living Room view (`living-room-2`), primarily at four bounces. Use low-SPP coverage and simplicity to break ties.
- **Requirements.** Support one through eight bounces, arbitrary progressive batches and reproducible inputs for a fixed revision, pixel, global sample index and seed. Preserve the finite-depth lighting target, material weights, probability density functions (PDFs), rejection rules, camera and existing PCG mode.
- **Decision boundary.** A is the preferred design to evaluate. Adoption requires reproducible equal-time improvement, consistent replay and no evidence of additional bias. The stride-five control remains the fallback. [Pending checks](#gaps-between-proof-and-practice) define what could reverse the decision.

## What changes in Zenith

The [renderer][host] defaults to `OwenSobol`, four bounces, one sample per frame and a 256 SPP target. The [CLI][cli] and [progressive renderer][progressive] both pass the sampler, seed and global sample range to the [same shader][bind]. In [`raygen`][ray], the global index is `first_sample + sample`. Dimensions 0 and 1 jitter the camera. A miss adds environment radiance. A hit adds emission, and a hit at the depth limit ends the path before another draw. The directional light uses deterministic visibility.

At each reached [`scatter`][scatter], the two coordinates `u.xy` drive azimuth and the second direction parameter. The scalar `u.z` selects a lobe. [Opaque][opaque] and [clear coat][coat] both use [`SurfaceMixture`][mix]. Some paths stop early, so the counts below are upper bounds per camera path.

For zero-based scatter index $b$, the first dimension of the triple changes from $2+5b$ to $2+3b$. All dimension indices in this document are zero-based.

| Input | Current dimensions | A |
| --- | --- | --- |
| Camera | 0, 1 | 0, 1 |
| First scatter | 2, 3, 4 | 2, 3, 4 |
| Second scatter | 7, 8, 9 | 5, 6, 7 |
| Third scatter | 12, 13, 14 | 8, 9, 10 |
| Fourth scatter | 17, 18, 19 | 11, 12, 13 |
| Eighth scatter | 37, 38, 39 | 23, 24, 25 |

For a limit of $B$ bounces, both layouts consume at most $D=2+3B$ scalar inputs. That gives 5, 14 and 26 at one, four and eight bounces. Only the addresses and scramble keys from the second scatter onward change. Old captures need their original layout for exact replay. Splitting one sequence across frames preserves each input whenever the global index and seed stay fixed. Floating-point sums can still differ with accumulation order.

The [direction table][table] reserves $2+5(8)=42$ rows, including padding after the last triple. A needs $2+3(8)=26$. With 32 four-byte words per row, the payload falls from 5,376 to 3,328 bytes if trimmed, saving 2,048 bytes (38.10%). [`SobolPoint.bxdf`][sampler] already skips unused rows. For an index whose Gray code has $h$ set bits, both layouts request $3h$ direction words and perform three value scrambles per reached event. Cache traffic, allocation granularity, divergent paths and total GPU time remain hardware and workload questions.

## What the estimator requires

### Correctness of the estimator

Fix one pixel and color channel. Let $F$ map the $D$ unit-interval inputs to the path contribution, ignoring unused coordinates. Its integral $I$ is the current finite-depth target. Let $U_i$ be the input vector for path $i$ under a randomized sampler. For $N$ paths, linearity gives

$$
I=\int_{[0,1)^D}F(u)\,du,\qquad
\widehat I_N=\frac{1}{N}\sum_{i=0}^{N-1}F(U_i),\qquad
\mathbb E[\widehat I_N]=\frac{1}{N}\sum_i I=I
$$

whenever each $U_i$ is jointly uniform and $F$ is integrable. The last step uses only the distribution of each path. Different paths may depend on each other. Uniform scalar marginals alone are insufficient. For independent uniforms $U,V$, $\mathbb E[UV]=1/4$. Setting $V=U$ keeps both marginals uniform but gives $\int_0^1u^2\,du=1/3$.

Condition on a fixed path history. For positive total lobe weight, let $p_k$ be the normalized weight of diffuse, base GGX or coat GGX lobe $k$. Let $q_k(\omega)$ be its solid-angle density on accepted directions, including the probability of acceptance. The mixture has density $q(\omega)=\sum_k p_kq_k(\omega)$. With $f(\omega)$ denoting the shader's scattering numerator including the cosine factor, the expected continuation weight over its accepted support $S$ is

$$
\sum_k p_k \int_S q_k(\omega)\frac{f(\omega)}{q(\omega)}\,d\omega
=\int_S f(\omega)\,d\omega .
$$

This assumes positive density wherever the target contributes. Rejection carries zero continuation weight and receives no retry. The [shader][scatter] evaluates the full mixture, checks the geometric normal and divides by the [mixture PDF][mix]. A keeps this mapping intact. Independent uniform inputs at each event would preserve the conditional law, hence the full path law by induction. That statement is conditional on the randomization model.

### Why correlations and cost matter

Let $Z_i=F(U_i)$ have finite common variance $\sigma^2$. Expanding the variance of the sum gives

$$
\operatorname{Var}(\widehat I_N)
=\frac{\sigma^2}{N}
+\frac{2}{N^2}\sum_{i<j}\operatorname{Cov}(Z_i,Z_j).
$$

Independent paths remove the covariance term. Stratification can make the sum negative by forcing samples into complementary regions. A poor projection can make it positive. For example, a fixed lobe interval $[0,1/16)$ gets exactly one sample with 16 equal one-dimensional strata. Sixteen independent draws miss it with probability $(15/16)^{16}=35.61\%$. This example requires all paths to reach the decision with the same threshold. Zenith's material and view change the threshold along different paths.

For a fixed dimension and a base-two digital sequence of fixed quality, ideal nested uniform scrambling gives variance $o(1/N)$ for square-integrable functions along $N=2^m$. If all mixed partial derivatives taken once per selected variable are square-integrable, the bound improves to $O(N^{-3}(\log N)^{D-1})$. At finite $N$ the bound $\Gamma\sigma^2/N$ can exceed independent sampling variance because the maximum gain coefficient $\Gamma$ can exceed one. [Pan and Owen, §§2.2–2.3][pan] give these bounds. [Owen, Theorem 17.5][owen] gives the smooth rate under the stronger assumption of continuous mixed derivatives. Visibility discontinuities, arbitrary prefixes and a finite hash prevent a direct rate prediction here.

### What a GPU millisecond buys

For sampler $s$, let $T_s(N)$ be mean [`path_tracing` GPU milliseconds][timing] per image and $V_s(N)$ the mean per-channel, per-pixel variance over randomized images. For $P$ pixels, $R\ge 2$ trials and linear RGB channel value $L_{rj}$ in trial $r$ at flattened channel index $j$, [Zenith][metrics] computes

$$
\widehat V_s(N)=\frac{\sum_{j=1}^{3P}\sum_{r=1}^{R}(L_{rj}-\bar L_j)^2}{3P(R-1)},
\qquad
\bar L_j=\frac{1}{R}\sum_{r=1}^{R} L_{rj}.
$$

The unit is squared linear radiance. The [measurement plan][trials] offsets the Sobol seed by the trial's start relative to the initial index. It preserves that seed across dispatches of the trial. Separate scrambles approximate independent replicates. Samples within a scramble are correlated.

At fixed SPP, use [the efficiency criterion in PBRT][efficiency], $\eta=1/(TV)$, with larger values preferred. If time falls by fraction $r$ and variance rises by fraction $q$, the product changes by $(1-r)(1+q)$. Improvement requires $(1-r)(1+q)<1$, equivalently $q<r/(1-r)$.

| GPU time saved | 1% | 3% | 5% | 10% | 20% |
| --- | ---: | ---: | ---: | ---: | ---: |
| Break-even variance increase | 1.01% | 3.09% | 5.26% | 11.11% | 25.00% |

The primary comparison is $V_s(N_s(t))$, where $N_s(t)$ is the largest measured sample count affordable in budget $t$. A fixed-SPP product predicts equal-time ordering directly when variance scales as $1/N$ and time scales as $N$. Scrambled sequences can violate the first condition and dispatch overhead can violate the second.

## A. Why the layout can help and hurt

### Exact coverage of the second direction pair

Consider one pixel, one seed and indices 0 through 15 **before path termination and direction warping**. Divide the two unit inputs into a $4\times4$ grid. Each cell is identified by the two highest fractional bits of each coordinate. The following calculation uses Zenith's [stored direction numerators][table] and [Gray-code reduction][sampler]. It is a deduction from this implementation.

1. For index $i$, the shader forms $g=i\oplus(i\gg1)$. The map is invertible because each index bit can be recovered from its Gray bit and the next higher index bit, starting at the top. Thus the four low bits $(g_0,g_1,g_2,g_3)$, least significant first, visit every binary vector once.
2. Each set bit $g_{j-1}$ selects direction column $j$. For these four columns the [table builder][builder] stores numerator $m_j$ shifted left by $32-j$ bits. Its leading two bits encode $\lfloor4m_j/2^j\rfloor$. For example, $m_3=3$ yields $\lfloor12/8\rfloor=1$, or binary `01`.
3. The shader combines selected columns by exclusive OR (XOR), which adds their bits modulo two. Stacking the two bits of the first coordinate and then the two of the second produces a four-row binary matrix $M$. The output cell is $Mg$ over the binary field.

| Zenith dimension | [Joe–Kuo][joe] dimension | First four numerators | Two leading bits of columns 1 to 4 |
| ---: | ---: | --- | --- |
| 5 | 6 | 1, 1, 3, 3 | `10 01 01 00` |
| 6 | 7 | 1, 3, 5, 13 | `10 11 10 11` |
| 7 | 8 | 1, 1, 5, 5 | `10 01 10 01` |
| 8 | 9 | 1, 1, 5, 5 | `10 01 10 01` |

The current pair uses rows from dimensions 7 and 8. A uses dimensions 5 and 6.

$$
M_{\mathrm{current}}=
\begin{pmatrix}
1&0&1&0\\
0&1&0&1\\
1&0&1&0\\
0&1&0&1
\end{pmatrix},
\qquad
M_A=
\begin{pmatrix}
1&0&0&0\\
0&1&1&0\\
1&1&1&1\\
0&1&0&1
\end{pmatrix}.
$$

The current matrix has two independent rows. For A, solving $M_Ag=0$ gives $g_0=0$, $g_1=g_2$, then $g_3=0$ and finally $g_1=0$. Only the zero vector remains, so the rank is four. A binary map of rank $r$ has $r$ independent output bits, hence $2^r$ reachable cells. The remaining $4-r$ free input bits give $2^{4-r}$ samples in each cell.

| Projection of the 16 inputs | Current | A |
| --- | --- | --- |
| Second direction, $4\times4$ | 4 cells with 4 samples each | 16 cells with 1 sample each |
| Camera horizontal jitter and second direction's first coordinate, $2\times2$ | 4 cells with 4 samples each | 2 cells with 8 samples each |

The second row is a counterexample to universal improvement. [Horizontal jitter][sampler] uses the reversed Gray code, so its top bit has row $(1,0,0,0)$. Dimension 7 has top row $(1,0,1,0)$, independent of the camera row. Dimension 5 repeats the camera row. The ranks therefore fall from two to one in this projection.

Both counts hold for any aligned block $16k,\ldots,16k+15$ within the index range. Higher Gray bits are constant within the block, contributing a fixed XOR offset. The low four bits still visit every vector. An arbitrary unaligned window or a subset surviving to bounce two lacks that guarantee.

### Why the implemented scramble preserves the counts

[`owen_scramble`][scramble] reverses the bits, adds a fixed key, applies four updates of the form $x\gets x\oplus(cx)$ with **even** constants, then reverses again. For a fixed key, addition permutes the low $k$ bits modulo $2^k$. In each update, bit $j$ of $cx$ depends only on bits below $j$ of $x$ because $c$ is even. Recovering input bits from the lowest upward therefore inverts every update on those $k$ bits. Reversal turns this into a permutation of leading $k$-bit prefixes. Returning the top 24 bits preserves the prefixes used here.

For a fixed pixel and seed, each dimension has its own fixed permutation. It relabels grid cells and preserves multiplicities. Even two different value scrambles cannot repair a rank defect. This argument needs no randomness assumption about the hash. It also explains why [Burley (§2.5 and Figure 4)][burley] distinguishes shuffling sample indices from scrambling sample values.

Prefix preservation alone cannot prove a jointly uniform path. At a fixed pixel and index the shader has one 32-bit seed and thus at most $2^{32}$ possible output vectors. Even a pair of independent 24-bit uniforms on the shader grid would require $2^{48}$ equally possible pairs. The counting argument limits the ideal model. It does not establish a detectable rendering bias.

### From counts to variance under explicit assumptions

For these two examples only, assume independent uniform nested permutations in different coordinates. Every target cell is then equally likely to receive any one source cell. Use a test function that returns one inside a chosen cell and zero elsewhere. Its true integral is the cell area.

- **Second direction alone.** The target area is $1/16$. A always returns $1/16$ for the sample mean. The current layout hits that cell with probability $4/16$ and returns $4/16$ on a hit, zero otherwise. Its mean is $1/16$ and variance is $(1/4)(1/4)^2-(1/16)^2=3/256$. Independent sampling has variance $(1/16)(15/16)/16=15/4096$. The current layout is 3.2 times worse than independent sampling for this function. A has zero variance.
- **Camera and direction together.** Choose the lower-left quadrant in the second row of the table. The current mean is exactly $1/4$ in every scramble. A returns $1/2$ or zero with equal probability, giving variance $(1/2)(1/2)^2-(1/4)^2=1/16$. The ordering reverses.

Real radiance mixes these interactions with visibility, texture variation, lobe selection, rejection and throughput. Their relative importance in Living Room is unknown. [Bonneel et al.][bonneel] construct a different table with guaranteed quality for selected consecutive pairs. Their rendering results motivate checking projections. They provide no such guarantee for every pair in this three-coordinate layout.

## Other eligible designs

### B. Reuse a shuffled two-dimensional pair per scatter

With fixed history, take independent unit uniforms $U,V$. Let $C_k=\sum_{\ell<k}p_\ell$ be the lower endpoint of lobe $k$. Select $K=k$ when $C_k\le U<C_k+p_k$ and remap $R=(U-C_k)/p_k$. For $p_k>0$ and $0\le r,v\le1$,

$$
\Pr(K=k,R\le r,V\le v)
=\Pr(C_k\le U<C_k+p_kr,V\le v)
=p_k r v .
$$

Dividing by $p_k$ gives $rv$. The remapped pair is conditionally uniform, so it yields the same mixture density. Using the original $U$ for direction would restrict it to the selected interval. Zero-weight bins must be skipped and rounding at the upper endpoint handled, as in [PBRT's `SampleDiscrete`][remap].

The path needs at most $2+2B=10$ scalar outputs at four bounces. Reusing the same two Sobol dimensions at each event also requires a different progressive index permutation per event to avoid repeated cross-event structure. Both coordinates of a pair share the shuffled index. [PBRT][padded] and [Cycles][cycles] show related designs. The extra permutation and conditional remap can offset saved work. Variable lobe boundaries can split strata unevenly.

### C. Keep Sobol through two scatters and use a PCG tail

At four bounces the first eight inputs use Sobol and the last six use the existing [PCG generator][scramble]. Model the early coordinates by $X_i$ and the tail by $Y_i$. Assume ideal independent uniform tails conditional on all prefixes, including independence between paths. Define $g(x)=\mathbb E[F(x,Y)]$ and $W=\mathbb E_X[\operatorname{Var}(F(X,Y)\mid X)]$.

Given all prefixes, the conditional mean of the estimator is the average of $g(X_i)$. Its conditional variance is the sum of the individual conditional variances divided by $N^2$. Taking expectations gives $NW/N^2=W/N$. The law of total variance yields

$$
\operatorname{Var}(\widehat I_{\mathrm{hybrid}})
=\operatorname{Var}\left(\frac{1}{N}\sum_i g(X_i)\right)+\frac{W}{N}.
$$

For $W>0$ the tail prevents $o(1/N)$ variance under this model. For $W=0$ the tail contributes no variance. A path that terminates early illustrates the latter case. Smooth reflections leading to a brightly lit diffuse surface can make late inputs important, as [Burley, §5.3][burley] observes. [GPU hash measurements][pcg] support PCG as a candidate but cannot establish independence or the cost of this hybrid in Zenith.

## Comparison and confirmed choice

Scores are engineering judgments on a 1 (poor) to 5 (strong) scale. Rank by expected joint GPU-time and variance efficiency first. Break ties by the arithmetic mean of low-SPP coverage and simplicity. The user placed joint efficiency first, with no numerical weights. Neither the current stride nor the existing PCG mode is a new design. Both serve as controls.

| Rank | Design | Efficiency | Low-SPP coverage | Simplicity | Secondary mean |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | A. Three contiguous Sobol inputs | 4 | 4 | 5 | 4.5 |
| 2 | B. Shuffled pairs and conditional remapping | 4 | 4 | 3 | 3.5 |
| 3 | C. Sobol prefix and PCG tail | 3 | 3 | 4 | 3.5 |

- **A** preserves the material contract with a single stride rule. The second direction pair improves at 16 SPP. The camera interaction and unchanged per-event operations limit confidence in efficiency and coverage.
- **B** offers strong local 2D coverage with fewer scalar outputs. Shuffling, interval arithmetic and handling boundaries complicate the material interface and make time savings uncertain.
- **C** reuses both existing generators. A depth cutoff adds a policy and a second stream. Its lost late-path stratification carries an unquantified cost in scenes with significant indirect light.

B initially looked preferable on output count. Accounting for the index shuffle, remapping cost and conditional strata removed that advantage in the efficiency estimate. A wins the tie because $(4+5)/2=4.5$ exceeds $(4+3)/2=3.5$. The user confirmed A with all three inputs per scatter. The strongest objection is the demonstrated loss in a camera–direction projection. If those interactions dominate, the primary criterion overrides the simplicity advantage.

Two shortcuts were excluded. Reusing the raw lobe selector as a direction variate violates the conditional sampling law. Reusing one identical Sobol pair across events with value scrambles alone leaves the leading-bit dependence intact. A different direction-number family could address more projections but would change an additional variable in this layout comparison.

## Existing Living Room evidence

The local post-removal archive contains a **control only**. It supplies the view, timing scale and units for future comparisons. There is no paired run for A, B or C. The `main-after` archive omits a Git hash. Its measurements describe the recorded run, with the exact binary revision unverified.

| Field | Recorded value |
| --- | --- |
| Source | `target/nee-removal-20270101-214555/main-after/living/`, run `1798811337844067200-29824`, `path_tracing.measure` |
| Workload | `living-room-2`, 1920 × 1080, Sobol, 4 bounces, 16 SPP, 8 trials, multiple scattering enabled |
| Device | NVIDIA GeForce RTX 4090, driver 621.47, GPU timing enabled, shader debug and Vulkan validation disabled |
| Camera | Position (2.250090, −6.178720, 1.311710), forward (−0.434272, 0.900038, −0.036612), projection scales (0.982697, 1.747017). Full precision and matrix in `run.json` |
| Lighting | `texture/minedump_flats_4k.hdr` at intensity 1, white directional light at intensity 1 toward (0.408248, −0.408248, 0.816497), exposure 1. Metrics use linear HDR before ACES |
| Trial inputs | For trial $j=0,\ldots,7$, first index and seed both equal $256+16j$. Images are `spp-16-trial-0.pfm` through `spp-16-trial-7.pfm` |
| Trial GPU ms | `trials.csv` in order gives 30.013120, 29.606976, 30.345632, 31.423872, 30.646432, 33.995136, 35.160256, 30.638848 |
| Aggregate | Mean 31.478784 ms. `metrics.csv` gives variance 0.10395356436525179 and pooled root mean squared error (RMSE) 0.3919936401288146 |
| Reference | `reference.pfm`, 32 SPP, first index and seed 384. Its own noise contributes to RMSE. Trial variance uses no reference |

The resulting control product is $31.478784\times0.1039535644\approx3.27233$ ms times squared linear radiance. Eight trials and a noisy reference cannot settle bias or a small efficiency difference. Files under `target/` are local build artifacts and may disappear. The values above preserve the relevant evidence independently of those files.

## Gaps between proof and practice

**All seven checks are pending.** Checks 1–5 cover A. Checks 6–7 apply if B or C is reconsidered. The specific test cases below are proposed for future validation.

Use the archived Living Room view and device settings. Compare a fresh stride-five control with A under matched build settings, driver, resolution, camera and lighting. Pair start indices and seeds at fixed SPP. For equal-time comparisons, fix the budgets before inspecting quality, choose the affordable SPP for each layout using separate timing runs, then compare independent trial groups. Report actual GPU time, unused budget and uncertainty across groups. Treat a whole randomized image as one replicate.

| ID | Assumption and actual gap | Required empirical check | Decision rule |
| --- | --- | --- | --- |
| 1 | The binary proof uses the specified columns and bit order. The existing [GPU validator][validator] decodes stride five and the [tests][tests] check 1D strata and camera grids. A stale decoder can hide or report wrong rows. | Compare GPU inputs against scalar table reductions for both layouts, several seeds and low and high aligned 16-sample blocks. Count occupied cells and multiplicities for both projections before tracing. | Require exact input agreement, direction counts 4 vs 16 and camera–direction counts 4 vs 2. Any mismatch invalidates the mapping under test. |
| 2 | Ideal independent permutations and continuous uniforms exceed the shader's 32-bit seed and 24-bit precision. Seed correlations or threshold rounding could shift means. | Across distinct seed sets and representative diffuse, glossy and coated surfaces, compare lobe frequencies, rejection rates, signed color differences and RMSE against matched controls and a common independent high-SPP reference. Check reference convergence separately. | A persistent shift beyond sampling and reference uncertainty blocks adoption. If uncertainty masks a meaningful shift, keep the result open. |
| 3 | Grid counts assume every sample reaches a fixed decision. Visibility, varying weights, termination and the camera interaction can reverse the variance gain. | Compare variance of the full image and fixed regions containing edges, reflections and indirect light. Record the fraction reaching each scatter and variance over 1–8 bounces at 1, 4, 16, 64 and 256 SPP. | One bounce must reproduce control inputs. At four bounces the whole-image equal-time result decides. Report local or depth-specific regressions and limit any claim to the cases that improve. |
| 4 | Aligned blocks and asymptotic bounds leave ordinary progressive prefixes unresolved. Batch boundaries may also change seeds or accumulation order. | Compare single captures to progressive prefixes of 3, 15, 17 and 31 SPP with unequal frame sizes. Separately replay unaligned capture ranges in one batch and in chunks. Check indexed inputs and accumulated linear RGB. | Require identical inputs within each layout and image differences consistent with floating-point summation error. A reset, repeated index or seed drift blocks adoption. Restrict low-SPP claims if off-grid prefixes regress. |
| 5 | A smaller table may leave memory traffic unchanged. Cache effects, path divergence and dispatch costs can outweigh coverage gains. The archive has no candidate timing. | Alternate matched runs and compare measured pass ms, $TV$ and variance at common time budgets. Record actual SPP and variance ratios by budget, with uncertainty across independent trial groups. | Prefer A only if the equal-time ratio $V_A/V_{\mathrm{current}}$ is reproducibly below 1 at the primary budgets. If the uncertainty interval contains 1, the benefit is unresolved. Retain the control if the result reverses. |
| 6 | B assumes exact interval arithmetic and beneficial reuse. Rare or zero weights, rounding and shuffle cost could erase its advantage. | Compare B against A for fixed lobe probabilities including 0, 1/16 and 1 and for actual coated surfaces. Check bin counts, conditional direction distributions, PDF agreement, GPU ms and equal-time variance. | Reject invalid bins, mismatched PDFs or systematic shifts. Reconsider B if it passes and consistently beats A at equal time. |
| 7 | C assumes independent tails with small $W$. Late diffuse events and deterministic PCG streams may violate this model. | Hold prefixes fixed and vary tail seeds to estimate conditional variance. Compare cutoffs at one, two and four scatters against all-Sobol at four and eight bounces, including reflective regions. Check means, GPU ms and equal-time variance. | Reconsider C only if the savings outweigh observed tail variance without a systematic shift. Drop a universal cutoff if the result depends on depth or material. |

The decision currently supported is to evaluate A first. No measured percentage reduction in Living Room variance or GPU time follows from this research.

## Project sources

Paths below are relative to the repository at the [baseline revision](#question-and-decision-criteria). The function names identify the contracts if line numbers move.

| Evidence | Source and location |
| --- | --- |
| Settings, binding and replay | [`path_tracing.rs`][host], `PathSampler`, `PathTracingSettings`, `PathTracingBatch::validate`, [`render`][bind] and [`render_progressive`][progressive]. [`path_tracing_cli.rs`][cli], `Options::sampling` |
| Draws and shading | [`path_tracing.slang`][ray], `raygen`, [`integrate_path` and `scatter`][scatter]. [`bxdf.slang`][input], `BxDFSampleInput`. [`opaque.slang`][opaque] and [`clearcoat.slang`][coat], `mixture`. [`surface_sampling.slang`][mix], `SurfaceMixture.pdf` and `sample` |
| Sequence construction | [`sampling.slang`][scramble], `path_random`, `owen_scramble` and [`SobolPoint.new`, `jitter`, `bxdf`][sampler]. [`sobol.rs`][table], `DIMENSIONS`, `PARAMETERS`, [`directions` and `upload`][builder] |
| Existing validation | [`sobol_validation.slang`][validator], `check_dimension`. [`tests/sampling.rs`][tests], `sobol_stratifies_all_dimensions_at_both_ends_of_the_sample_range` and its camera grid check |
| Measurement | [`analyze/path_tracing.rs`][trials], `MeasurementPlan::batch`, [`PathTracingAnalysis::render_batch`][timing] and [`measure`][measure]. [`analyze/metrics.rs`][metrics], `ImageStatistics::add` and `metrics`. The [run record](#existing-living-room-evidence) gives inputs and results |

## Published evidence and implementations

1. Stephen Joe and Frances Y. Kuo, [*Constructing Sobol Sequences with Better Two-Dimensional Projections*](https://doi.org/10.1137/070709359), SIAM Journal on Scientific Computing 30, 2635–2654 (2008). Their [direction-number release][joe] (16 September 2010), entry `new-joe-kuo-6.21201` and warning on weights, explains the preference for earlier variables and its limits for successive interactions. The projection proof uses the exact rows in Zenith.
2. Art B. Owen, [*Practical quasi-Monte Carlo integration*][owen], January 2023, chapter 17, Theorems 17.4–17.5 and the correction discussed after 17.5. The finite-sample bound and the smooth-integrand rate have different hypotheses.
3. Zexin Pan and Art B. Owen, [*The nonzero gain coefficients of Sobol's sequences are always powers of two*][pan], arXiv:2106.10534v1 (19 June 2021), §§2.2–2.3 and 3. The variance decomposition and gain bounds concern randomized digital nets.
4. Brent Burley, [*Practical Hash-based Owen Scrambling*][burley], Journal of Computer Graphics Techniques 9(4), 1–20 (2020), §§2.3–2.5, Figure 4, §§3–4 and 5.2–5.3. These cover nested permutations, reuse, hash quality and deep paths.
5. Nicolas Bonneel, David Coeurjolly, Jean-Claude Iehl and Victor Ostromoukhov, [*Sobol' Sequences with Guaranteed-Quality 2D Projections*][bonneel], ACM Transactions on Graphics 44(4), August 2025, DOI `10.1145/3730821`. Figure 1 and §5.2 describe their construction. Figure 12 reports mean absolute error for 17- and 35-dimensional renders, a different metric and layout.
6. Matt Pharr, Wenzel Jakob and Greg Humphreys, *Physically Based Rendering*, fourth edition (2023), [§2.1.4][efficiency] on estimator efficiency, [§2.3.1][remap] on remapped discrete selection and [§8.7.5][padded] on padded Sobol sampling, Figures 8.36–8.37.
7. Blender Foundation, [Cycles v4.3.0, `sobol_burley.h`][cycles] (2024), `sobol_burley_sample_2D`, lines 116–131. The function folds the dimension set into the seed and shuffles the index before evaluating both coordinates.
8. Mark Jarzynski and Marc Olano, [*Hash Functions for GPU Rendering*][pcg], Journal of Computer Graphics Techniques 9(3), 20–38 (2020), Figure 5 and accompanying discussion of PCG quality and cost. The paper benchmarks hashes in isolation.

[host]: ../../zenith-renderer/src/path_tracing.rs#L14
[bind]: ../../zenith-renderer/src/path_tracing.rs#L290
[progressive]: ../../zenith-renderer/src/path_tracing.rs#L332
[cli]: ../../zenith-sandbox/examples/support/path_tracing_cli.rs#L34
[ray]: ../../content/shaders/path_tracing.slang#L125
[scatter]: ../../content/shaders/path_tracing.slang#L69
[input]: ../../content/shaders/brdf/bxdf.slang#L6
[opaque]: ../../content/shaders/brdf/opaque.slang#L75
[coat]: ../../content/shaders/brdf/clearcoat.slang#L66
[mix]: ../../content/shaders/brdf/surface_sampling.slang#L29
[scramble]: ../../content/shaders/raytracing/sampling.slang#L1
[sampler]: ../../content/shaders/raytracing/sampling.slang#L33
[table]: ../../zenith-renderer/src/path_tracing/sobol.rs#L3
[builder]: ../../zenith-renderer/src/path_tracing/sobol.rs#L52
[validator]: ../../content/shaders/sobol_validation.slang#L11
[tests]: ../../zenith-renderer/src/path_tracing/tests/sampling.rs#L95
[trials]: ../../zenith-renderer/src/analyze/path_tracing.rs#L26
[timing]: ../../zenith-renderer/src/analyze/path_tracing.rs#L111
[measure]: ../../zenith-renderer/src/analyze/path_tracing.rs#L190
[metrics]: ../../zenith-renderer/src/analyze/metrics.rs#L83
[joe]: https://web.maths.unsw.edu.au/~fkuo/sobol/
[owen]: https://artowen.su.domains/mc/practicalqmc.pdf#page=118
[pan]: https://arxiv.org/pdf/2106.10534
[burley]: https://jcgt.org/published/0009/04/01/paper.pdf
[bonneel]: https://perso.liris.cnrs.fr/david.coeurjolly/publication/one-two-seq-25/
[efficiency]: https://pbr-book.org/4ed/Monte_Carlo_Integration/Monte_Carlo_Basics
[remap]: https://pbr-book.org/4ed/Monte_Carlo_Integration/Sampling_Using_the_Inversion_Method
[padded]: https://pbr-book.org/4ed/Sampling_and_Reconstruction/Sobol_Samplers
[cycles]: https://raw.githubusercontent.com/blender/blender/v4.3.0/intern/cycles/kernel/sample/sobol_burley.h#L116-L131
[pcg]: https://jcgt.org/published/0009/03/02/paper.pdf
