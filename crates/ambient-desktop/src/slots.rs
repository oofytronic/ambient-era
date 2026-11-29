//! A bar of three slots whose middle one is always in the middle of the bar.
//!
//! A row cannot do this: a row gives whatever is left to its elements one way or another, so
//! when the left one is long the middle one moves. Here the middle element is measured first
//! and put at the exact middle. The left and right slots get what is left on each side, which is
//! the same on both, and the right one is against the right edge.
//!
//! The left slot is for a title in a field, which clips what does not fit. When the title is
//! wider than its slot a small `…` is drawn over the clipped end, which is how a title that is
//! cut off is told from one that is not.

use iced::advanced::layout::{Limits, Node};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, mouse, overlay, renderer};
use iced::{Element, Length, Rectangle, Size, Theme, Vector};

use super::Message;

/// The least the left and right slots keep, so the middle cannot push the title to nothing.
const MIN_SIDE: f32 = 200.0;
/// Room kept between a slot and the middle.
const GAP: f32 = 12.0;
/// How wide the mark that shows a title is cut off is.
pub(super) const MARK: f32 = 20.0;

pub(super) struct Slots<'a> {
    /// Left, middle, right, and the mark, in that order.
    children: Vec<Element<'a, Message>>,
    /// How wide the title would be if nothing cut it off.
    title: f32,
    cut: bool,
}

/// `left`, `middle`, and `right` in a bar. `title` is how wide the text in `left` wants to be, and
/// `mark` is what is drawn over its end when that is more than the room it has.
pub(super) fn slots<'a>(
    left: Element<'a, Message>,
    middle: Element<'a, Message>,
    right: Element<'a, Message>,
    title: f32,
    mark: Element<'a, Message>,
) -> Element<'a, Message> {
    Element::new(Slots {
        children: vec![left, middle, right, mark],
        title,
        cut: false,
    })
}

impl Widget<Message, Theme, iced::Renderer> for Slots<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let children: Vec<&dyn Widget<Message, Theme, iced::Renderer>> =
            self.children.iter().map(Element::as_widget).collect();
        tree.diff_children(&children);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) -> Node {
        let max = limits.max();
        let width = if max.width.is_finite() {
            max.width
        } else {
            0.0
        };
        let mut nodes: Vec<Node> = Vec::with_capacity(4);
        // The middle first, as wide as it needs to be but leaving the sides their room.
        let room = (width - 2.0 * MIN_SIDE).max(0.0);
        let Some((middle, middle_tree)) = self.children.get_mut(1).zip(tree.children.get_mut(1))
        else {
            return Node::new(Size::ZERO);
        };
        let middle_node = middle.as_widget_mut().layout(
            middle_tree,
            renderer,
            &Limits::new(Size::ZERO, Size::new(room, max.height)),
        );
        let middle_width = middle_node.size().width;
        let side = ((width - middle_width) / 2.0 - GAP).max(0.0);
        let side_limits = Limits::new(Size::ZERO, Size::new(side, max.height));
        let mut sides: Vec<Node> = Vec::new();
        for at in [0_usize, 2, 3] {
            let (Some(child), Some(child_tree)) =
                (self.children.get_mut(at), tree.children.get_mut(at))
            else {
                continue;
            };
            let limits = if at == 3 {
                Limits::new(Size::ZERO, Size::new(MARK, max.height))
            } else {
                side_limits
            };
            sides.push(child.as_widget_mut().layout(child_tree, renderer, &limits));
        }
        let mut sides = sides.into_iter();
        let (Some(left), Some(right), Some(mark)) = (sides.next(), sides.next(), sides.next())
        else {
            return Node::new(Size::ZERO);
        };
        let height = left
            .size()
            .height
            .max(middle_node.size().height)
            .max(right.size().height);
        let centered = |node: Node, x: f32| {
            let y = (height - node.size().height) / 2.0;
            node.move_to(iced::Point::new(x, y))
        };
        self.cut = self.title > left.size().width + 1.0;
        let mark_x = (left.size().width - MARK).max(0.0);
        let right_x = (width - right.size().width).max(0.0);
        nodes.push(centered(left, 0.0));
        nodes.push(centered(middle_node, (width - middle_width) / 2.0));
        nodes.push(centered(right, right_x));
        nodes.push(centered(mark, mark_x));
        Node::with_children(Size::new(width, height), nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for (at, ((child, tree), layout)) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
        {
            if at == 3 && !self.cut {
                continue;
            }
            child
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((child, tree), layout) in self
                .children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child
                    .as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
