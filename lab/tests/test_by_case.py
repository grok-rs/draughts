"""The product by cases of `designs.py`. Needs torch only, unlike the other tests of the designs."""

import pytest

import designs

torch = pytest.importorskip("torch")


@pytest.mark.parametrize("cases, rows", [(designs.HELD, 64), (designs.BUCKETS, 256)])
@pytest.mark.parametrize("which", ["all", "two", "one"])
def test_product_by_case(which, cases, rows):
    """Values and gradients are those of the product with the weights of all cases and a choice afterwards."""
    random = torch.Generator().manual_seed(4)
    held = torch.randint(0, cases, (1000,), generator=random)
    held = {"all": held, "two": held % 2 * (cases - 1), "one": held * 0 + 4}[which]
    hidden = torch.rand(2, 1000, 24, dtype=torch.float64, generator=random, requires_grad=True)
    weights = [torch.randn(2, 24, cases * n, dtype=torch.float64, generator=random, requires_grad=True) for n in (1, 5)]
    wanted = torch.cat([(hidden @ w).unflatten(2, (cases, -1))[:, torch.arange(1000), held] for w in weights], 2)
    found = torch.cat(designs.by_case(hidden, weights, cases, held, rows), 2)
    assert found.shape == (2, 1000, 6) and torch.allclose(found, wanted, rtol=1e-12)
    pull = torch.randn(found.shape, dtype=torch.float64, generator=random)
    for a, b in zip(*(torch.autograd.grad((x * pull).sum(), (hidden, *weights)) for x in (found, wanted)), strict=True):
        assert torch.allclose(a, b, rtol=1e-12, atol=1e-12)
