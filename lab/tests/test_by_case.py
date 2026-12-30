"""The product by cases of `designs.py`. Needs torch only, unlike the other tests of the designs."""

import pytest

import designs

torch = pytest.importorskip("torch")


@pytest.mark.parametrize("cases", ["all", "two", "one"])
def test_product_by_case(cases):
    """Values and gradients are those of the product with the weights of all cases and a choice afterwards."""
    random = torch.Generator().manual_seed(4)
    held = torch.randint(0, designs.HELD, (1000,), generator=random)
    held = {"all": held, "two": held % 2 * (designs.HELD - 1), "one": held * 0 + 7}[cases]
    hidden = torch.rand(2, 1000, 24, dtype=torch.float64, generator=random, requires_grad=True)
    weights = torch.randn(2, 24, designs.HELD * 5, dtype=torch.float64, generator=random, requires_grad=True)
    every = (hidden @ weights).unflatten(2, (designs.HELD, -1))
    wanted = every[:, torch.arange(1000), held]
    found = designs.by_case(hidden, weights, held)
    assert found.shape == (2, 1000, 5) and torch.allclose(found, wanted, rtol=1e-12)
    pull = torch.randn(found.shape, dtype=torch.float64, generator=random)
    for a, b in zip(*(torch.autograd.grad((x * pull).sum(), (hidden, weights)) for x in (found, wanted)), strict=True):
        assert torch.allclose(a, b, rtol=1e-12, atol=1e-12)
